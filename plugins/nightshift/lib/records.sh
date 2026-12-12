#!/usr/bin/env bash
# records.sh — the header of a record file, and the prose after it.
#
# A record starts with two fence lines, and the first of them is the first line of the file.
# Between them each field is one `key: value` line, or `key:` when the value is empty. The value
# is everything after the first colon and space, so a colon inside the value stays part of it.
# Nothing is nested, listed or quoted. The prose after the closing fence is the body. A file
# that does not open and close that way has no header, so every key is empty and so is the body.
# The first field of a key is the one that is read and written.
#
# A parked decision is one file under the run's inbox/decisions folder. Its name is the title's
# slug and a new id, and that id is how `ns decide` finds the file. The text before the first ` · `
# is the title; the rest is the body, including any Default or Rollback line. A title that is
# already parked and still open keeps its file: a bullet that answers it sets that file's status
# and adds the answer to its text. The header names the punch-list item by its number and title.
# `by` and `answered` are written when the decision is answered. A watchman revival, or a stop at
# a usage limit, is a notice instead: `kind: notice`, the item as `during`, and no status. An
# older file that still carries an id, or a notice written as an open decision, still reads.
# Readers that expect parking-lot bullets read ns_parking_entries, which writes those bullets from
# the decision files into run/.parking-entries when a decision file or the folder is newer. With no
# decisions folder the path is the parking lot, so a workspace that has not started keeping
# decision files reads as before.

# The programs this module runs sit beside it.
_ns_records_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_records_dir" != "${BASH_SOURCE[0]}" ] || _ns_records_dir=.

# Space, U+00B7, space: the separator between the parts of a parking-lot bullet.
_NS_DECISION_SEP=" $(printf '\302\267') "

# _ns_record_header_awk <op> <file> <key> <value> — run record-header.awk. The key and the value
# are given to awk in the environment, so a backslash in them stays a backslash. BINMODE keeps a
# carriage return where gawk on Windows would drop it. Status 2 when a
# write has no header.
_ns_record_header_awk() {
  local op file key value ended mark nl
  op="$1"
  file="$2"
  key="${3-}"
  value="${4-}"
  ended=0
  nl=$'\n'
  mark=$(tail -c 1 "$file" 2>/dev/null; printf x)
  if [ "$mark" = "${nl}x" ]; then
    ended=1
  fi
  NS_RECORD_KEY="$key" NS_RECORD_VALUE="$value" \
    LC_ALL=C awk -v BINMODE=3 -v op="$op" -v ended="$ended" -f "$_ns_records_dir/record-header.awk" "$file"
}

# ns_record_header_get <file> <key> — the value of one header field, or nothing.
ns_record_header_get() {
  local key="${2-}"
  { [ -f "$1" ] && [ ! -L "$1" ]; } || return 0
  [ -n "$key" ] || return 0
  _ns_record_header_awk get "$1" "$key" ""
}

# ns_record_header_body <file> — the bytes after the header, or nothing when the file has none.
ns_record_header_body() {
  { [ -f "$1" ] && [ ! -L "$1" ]; } || return 0
  _ns_record_header_awk body "$1" "" ""
}

# ns_record_header_set <file> <key> <value> — replace one header field, or add it before the
# closing fence. The new text is written beside the file and then moved into place. Other lines
# stay byte for byte, including a Windows line ending. An empty value is written as `key:`.
# Status 1 when the file is missing, a link, or has no header, or the key or value is not one line.
ns_record_header_set() {
  local f="$1" key="${2-}" value="${3-}" tmp
  { [ -f "$f" ] && [ ! -L "$f" ]; } || return 1
  [ -n "$key" ] || return 1
  case "$key" in *:*) return 1 ;; esac
  case "$key" in *$'\n'*|*$'\r'*) return 1 ;; esac
  case "$value" in *$'\n'*|*$'\r'*) return 1 ;; esac
  tmp="$f.$$"
  if ! _ns_record_header_awk set "$f" "$key" "$value" >"$tmp"; then
    rm -f "$tmp"
    return 1
  fi
  if [ ! -s "$tmp" ] && [ -s "$f" ]; then
    rm -f "$tmp"
    return 1
  fi
  mv "$tmp" "$f" || { rm -f "$tmp"; return 1; }
}

# _ns_decision_field <key> <value> — one header line. An empty value is `key:`.
_ns_decision_field() {
  if [ -n "${2-}" ]; then
    printf '%s: %s\n' "$1" "$2"
  else
    printf '%s:\n' "$1"
  fi
}

# _ns_decision_run_name <ns> — the run folder the decision file is written in.
_ns_decision_run_name() {
  local ns="$1" run="" parent=""
  ns_layout_run_set run "$ns" 2>/dev/null || return 0
  parent="$(ns_layout_helper_field "$ns" "$run" parent 2>/dev/null)" || parent=""
  if [ -n "$parent" ] && ns_run_name_ok "$parent"; then
    printf '%s' "$parent"
  else
    printf '%s' "$run"
  fi
}

# _ns_decision_item_id <ns> — the item the decision belongs to: a helper's item, or the id of the
# item being worked. Nothing when the shift has no item to name.
_ns_decision_item_id() {
  local ns="$1" project run="" mine="" label="" punch="" id=""
  case "$ns" in
    */.nightshift) project="${ns%/.nightshift}" ;;
    *) return 0 ;;
  esac
  if ns_layout_run_set run "$ns" 2>/dev/null; then
    mine="$(ns_layout_helper_field "$ns" "$run" item 2>/dev/null)" || mine=""
    if [ -n "$mine" ]; then
      printf '%s' "$mine"
      return 0
    fi
  fi
  label="$(ns_active_item "$project" 2>/dev/null)" || return 0
  [ -n "$label" ] || return 0
  ns_layout_set punch "$ns" punch-list 2>/dev/null || return 0
  [ -f "$punch" ] && [ ! -L "$punch" ] || return 0
  id="$(ns_item_id_for "$punch" "$label" 2>/dev/null)" || id=""
  printf '%s' "$id"
}

# _ns_decision_file_id <file> — the id at the end of the file name, when it is one. The header's
# id, on a file that still has one, is read by the caller.
_ns_decision_file_id() {
  local base="${1##*/}"
  base="${base%.md}"
  case "$base" in
    *-*) base="${base##*-}" ;;
  esac
  case "$base" in
    [a-z][a-z0-9][a-z0-9][a-z0-9]) printf '%s' "$base" ;;
  esac
}

# _ns_decision_item_label <ns> — the item as a person reads it: `Item 11 — title`. The title's
# own words when it has no number to split off. Nothing when the shift has no item to name.
_ns_decision_item_label() {
  local ns="$1" id="" punch="" label="" nn="" title="" dash
  id="$(_ns_decision_item_id "$ns")"
  [ -n "$id" ] || return 0
  ns_layout_set punch "$ns" punch-list 2>/dev/null || return 0
  [ -f "$punch" ] && [ ! -L "$punch" ] || return 0
  label="$(ns_item_rows "$punch" | awk -F '\t' -v id="$id" '$2 == id { printf "%s", $1; exit }')"
  [ -n "$label" ] || return 0
  nn="$(ns_receipt_nn "$label")"
  title="$(ns_receipt_title "$label")"
  [ -n "$title" ] || title="$label"
  dash="$(printf '\342\200\224')"
  if [ -n "$nn" ] && [ "$title" != "$label" ]; then
    printf 'Item %s %s %s' "$nn" "$dash" "$title"
  else
    printf '%s' "$label"
  fi
}

# _ns_watch_notice_title <title> — status 0 when the title is a watchman revival or a stop at a
# usage limit. Those notes are information. A different note stays a decision.
_ns_watch_notice_title() {
  case "$1" in
    '[notice]'*) ;;
    *) return 1 ;;
  esac
  case "$1" in
    *revived*|*'usage limit'*) return 0 ;;
  esac
  return 1
}

# _ns_record_is_notice <file> — status 0 for a notice, including one an older shift wrote as an
# open decision. The caller has a regular file.
_ns_record_is_notice() {
  local title
  [ "$(ns_record_header_get "$1" kind)" = notice ] && return 0
  title="$(ns_record_header_body "$1" | awk 'NR == 1 { sub(/\r$/, ""); sub(/^# /, ""); print; exit }')"
  _ns_watch_notice_title "$title"
}

# _ns_decision_parse <bullet> — title, status, by, the rest of the prose, and each Default or
# Rollback line. A line break and the indentation after it read as one space, the way the inbox
# reader joins a wrapped bullet. status is open when the bullet carries no disposition.
# The last disposition is the one that counts.
_ns_decision_parse() {
  printf '%s\n' "$1" | LC_ALL=C awk -v sep="$_NS_DECISION_SEP" -v dispositions="$NS_REVIEW_DISPOSITIONS" '
    function marker(s) { return s ~ /^ *(- )?(\*\*)?(Default|Rollback):/ }
    BEGIN {
      nnames = split(dispositions, names, "|")
      map["rejected-because"] = "rejected"
      map["accepted-tradeoff"] = "approved"
      map["answered"] = "approved"
      map["ignored"] = "ignored"
      map["fixed"] = "approved"
    }
    {
      line = $0
      sub(/\r$/, "", line)
      if (marker(line)) markers[++nm] = line
      else raw[++np] = line
    }
    END {
      prose = raw[1]
      for (i = 2; i <= np; i++) prose = prose "\n" raw[i]
      gsub(/[ \t]*\r?\n[ \t]*/, " ", prose)
      sub(/^- /, "", prose)
      sub(/^ +/, "", prose)
      sub(/ +$/, "", prose)
      at = index(prose, sep)
      if (at > 0) {
        title = substr(prose, 1, at - 1)
        rest = substr(prose, at + length(sep))
      } else {
        title = prose
        rest = ""
      }
      sub(/^ +/, "", title)
      sub(/ +$/, "", title)
      sub(/^ +/, "", rest)
      sub(/ +$/, "", rest)
      low = tolower(prose)
      best = 0
      which = ""
      for (i = 1; i <= nnames; i++) {
        needle = sep names[i]
        from = 0
        while (from < length(low)) {
          found = index(substr(low, from + 1), needle)
          if (found == 0) break
          at = from + found
          if (at > best) {
            best = at
            which = names[i]
          }
          from = at
        }
      }
      status = "open"
      by = ""
      if (which != "") status = map[which]
      if (which == "answered" && best > 0) {
        after = substr(prose, best + length(sep) + length(which))
        if (index(tolower(after), " by ") == 1) {
          name = substr(after, 5)
          colon = index(name, ":")
          if (colon > 1) name = substr(name, 1, colon - 1)
          sub(/^ +/, "", name)
          sub(/ +$/, "", name)
          by = name
        }
      }
      printf "T\t%s\n", title
      printf "S\t%s\n", status
      printf "B\t%s\n", by
      printf "R\t%s\n", rest
      for (i = 1; i <= nm; i++) printf "M\t%s\n", markers[i]
    }
  '
}

# _ns_decision_titled <dir> <title> — every open decision file with that title, one per line.
_ns_decision_titled() {
  local f heading
  for f in "$1"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] && [ "$(ns_record_header_get "$f" status)" = open ] || continue
    heading="$(ns_record_header_body "$f" | awk 'NR == 1 { sub(/^# /, ""); print; exit }')"
    [ "$heading" = "$2" ] || continue
    printf '%s\n' "$f"
  done
}

# _ns_decision_prose <file> — a decision file's text below its title, markers left out, as one line.
_ns_decision_prose() {
  ns_record_header_body "$1" | LC_ALL=C awk '
    NR == 1 { next }
    /^ *(- )?(\*\*)?(Default|Rollback):/ { next }
    { line = $0; sub(/\r$/, "", line); gsub(/^[ \t]+|[ \t]+$/, "", line); if (line == "") next
      text = (text == "") ? line : text " " line }
    END { print text }'
}

# _ns_decision_taken <dir> — the ids already written there, separated by spaces.
_ns_decision_taken() {
  local dir="$1" f id taken=""
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    id="$(ns_record_header_get "$f" id)"
    [ -n "$id" ] || id="$(_ns_decision_file_id "$f")"
    [ -n "$id" ] || continue
    taken="$taken $id"
  done
  printf '%s' "${taken# }"
}

# _ns_notice_store <ns> <dir> <title> <rest> <markers> — one notice file. The caller holds the lock
# and has already checked the directory. No status, by or answered: a notice asks nothing.
_ns_notice_store() {
  local ns="$1" dir="$2" title="$3" rest="$4" markers="$5"
  local run during created id taken slug base dest tmp tries=0
  mkdir -p "$dir" || return 1
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 1
  run="$(_ns_decision_run_name "$ns")"
  during="$(_ns_decision_item_label "$ns")"
  created="$(ns_local_now 2>/dev/null || true)"
  case "$run$during$created" in *$'\n'*|*$'\r'*) return 1 ;; esac
  taken="$(_ns_decision_taken "$dir")"
  dest=""
  while [ "$tries" -lt 8 ]; do
    tries=$((tries + 1))
    id="$(ns_item_new_id "$ns" "$taken")" || return 1
    taken="$taken $id"
    slug="$(ns_receipt_slug "$title")"
    if [ -n "$slug" ]; then base="${slug}-${id}.md"; else base="${id}.md"; fi
    case "$base" in */* | *\\*) return 1 ;; esac
    dest="$dir/$base"
    [ -e "$dest" ] || break
    dest=""
  done
  [ -n "$dest" ] || return 1
  tmp="$dir/.$base.tmp.$$"
  {
    printf '%s\n' '---' 'kind: notice'
    _ns_decision_field run "$run"
    [ -z "$during" ] || _ns_decision_field during "$during"
    _ns_decision_field created "$created"
    printf '%s\n' '---'
    printf '# %s\n' "$title"
    if [ -n "$rest" ] || [ -n "$markers" ]; then printf '\n'; fi
    if [ -n "$rest" ]; then printf '%s\n' "$rest"; fi
    if [ -n "$rest" ] && [ -n "$markers" ]; then printf '\n'; fi
    if [ -n "$markers" ]; then printf '%s\n' "$markers"; fi
  } >"$tmp" || { rm -f "$tmp"; return 1; }
  mv "$tmp" "$dest" || { rm -f "$tmp"; return 1; }
}

# _ns_decision_store <ns> <bullet> — write one decision file. The caller holds the lock.
# An open bullet with the same title and text as an open decision is that decision, already
# parked; with other text it is a decision of its own and gets its own file. A bullet that carries
# an answer settles the open decision with its title. A watchman revival, or a stop at a usage
# limit, is a notice instead.
# Status 3 means the bullet was not stored and belongs back in the parking lot: it has no title,
# or it answers a title two open decisions share, so which one it settles is not known.
_ns_decision_store() {
  local ns="$1" bullet="${2-}" parsed title="" status="open" by="" rest="" markers=""
  local row kind val dir run item created id taken slug base dest tmp tries=0 known one
  [ -n "$bullet" ] || return 0
  parsed="$(_ns_decision_parse "$bullet")" || return 1
  while IFS= read -r row || [ -n "$row" ]; do
    kind="${row%%$'\t'*}"
    val="${row#*$'\t'}"
    case "$kind" in
      T) title="$val" ;;
      S) status="$val" ;;
      B) by="$val" ;;
      R) rest="$val" ;;
      M)
        if [ -n "$markers" ]; then markers="$markers"$'\n'"$val"
        else markers="$val"
        fi
        ;;
    esac
  done <<<"$parsed"
  [ -n "$title" ] || return 3
  case "$status" in
    open | approved | rejected | ignored) ;;
    *) status=open ;;
  esac
  case "$title$by$rest" in *$'\n'*|*$'\r'*) return 1 ;; esac
  dir="$(ns_layout_path "$ns" parked)" || return 1
  if [ -L "$dir" ]; then return 1; fi
  if _ns_watch_notice_title "$title"; then
    _ns_notice_store "$ns" "$dir" "$title" "$rest" "$markers"
    return
  fi
  known="$(_ns_decision_titled "$dir" "$title")"
  if [ -n "$known" ] && [ "$status" = open ]; then
    while IFS= read -r one; do
      [ "$(_ns_decision_prose "$one")" != "$rest" ] || return 0
    done <<<"$known"
  elif [ -n "$known" ]; then
    case "$known" in *$'\n'*) return 3 ;; esac
    [ -z "$rest" ] || printf '\n%s\n' "$rest" >>"$known" || return 1
    if [ -n "$by" ]; then ns_record_header_set "$known" by "$by" || return 1; fi
    ns_record_header_set "$known" answered "$(ns_local_now)" &&
      ns_record_header_set "$known" status "$status"
    return
  fi
  mkdir -p "$dir" || return 1
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 1
  run="$(_ns_decision_run_name "$ns")"
  item="$(_ns_decision_item_label "$ns")"
  created="$(ns_local_now 2>/dev/null || true)"
  case "$run$item$created" in *$'\n'*|*$'\r'*) return 1 ;; esac
  taken="$(_ns_decision_taken "$dir")"
  dest=""
  while [ "$tries" -lt 8 ]; do
    tries=$((tries + 1))
    id="$(ns_item_new_id "$ns" "$taken")" || return 1
    taken="$taken $id"
    slug="$(ns_receipt_slug "$title")"
    if [ -n "$slug" ]; then base="${slug}-${id}.md"; else base="${id}.md"; fi
    case "$base" in */* | *\\*) return 1 ;; esac
    dest="$dir/$base"
    [ -e "$dest" ] || break
    dest=""
  done
  [ -n "$dest" ] || return 1
  tmp="$dir/.$base.tmp.$$"
  {
    printf '%s\n' '---' 'kind: decision'
    _ns_decision_field run "$run"
    [ -z "$item" ] || _ns_decision_field item "$item"
    _ns_decision_field status "$status"
    [ "$status" = open ] || [ -z "$by" ] || _ns_decision_field by "$by"
    _ns_decision_field created "$created"
    [ "$status" = open ] || _ns_decision_field answered "$created"
    printf '%s\n' '---'
    printf '# %s\n' "$title"
    if [ -n "$rest" ] || [ -n "$markers" ]; then printf '\n'; fi
    if [ -n "$rest" ]; then printf '%s\n' "$rest"; fi
    if [ -n "$rest" ] && [ -n "$markers" ]; then printf '\n'; fi
    if [ -n "$markers" ]; then printf '%s\n' "$markers"; fi
  } >"$tmp" || { rm -f "$tmp"; return 1; }
  mv "$tmp" "$dest" || { rm -f "$tmp"; return 1; }
}

# _ns_decision_entries <parking-lot> — a work directory whose entries file holds each bullet below
# the rule, separated by a NUL, and whose left file holds the other text there. The inbox reader
# finds the bullets.
# Prints the work directory. The caller removes it.
_ns_decision_entries() {
  local lot="$1" work filed
  work="$(mktemp -d "${TMPDIR:-/tmp}/ns-decision.XXXXXX")" || return 1
  filed="$work/filed"
  : >"$filed"
  if awk '{ line = $0; sub(/\r$/, "", line) } line ~ /^--- *$/ { found = 1; exit } END { if (found) exit 0; exit 1 }' "$lot"; then
    awk '{ sub(/\r$/, "") } /^--- *$/ { seen = 1; next } seen { print }' "$lot" >"$work/below" || {
      rm -rf "$work"
      return 1
    }
  else
    cp "$lot" "$work/below" || { rm -rf "$work"; return 1; }
  fi
  if ! awk -v op=file -v filed="$filed" -v dispositions='*' \
    -f "$_ns_records_dir/inbox-entries.awk" "$work/below" >"$work/left"; then
    rm -rf "$work"
    return 1
  fi
  awk '
    function marker(s) { return s ~ /^ *(- )?(\*\*)?(Default|Rollback):/ }
    function startp(s) { return s ~ /^- / && !marker(s) }
    function emit() { if (entry != "") printf "%s%c", entry, 0 }
    {
      line = $0
      sub(/\r$/, "", line)
      if (startp(line) && entry != "") { emit(); entry = line; next }
      if (entry == "") { if (startp(line)) entry = line; next }
      entry = entry "\n" line
    }
    END { emit() }
  ' "$filed" >"$work/entries" || { rm -rf "$work"; return 1; }
  printf '%s\n' "$work"
}

# ns_decision_park <ns> <bullet> — write today's parking-lot bullet as its own file, under the lock,
# and rebuild the decisions pages. A decision already parked open with the same title and text is not
# written again. A bullet that cannot be stored is refused with the reason.
ns_decision_park() {
  local ns="${1-}" bullet="${2-}" rc=0
  [ -n "$ns" ] && [ -n "$bullet" ] || return 1
  ns_lock "$ns" || return 1
  _ns_decision_store "$ns" "$bullet" || rc=$?
  ns_unlock "$ns" || :
  if [ "$rc" -eq 3 ]; then
    printf 'ns: the decision was not parked: it has no title, or two open decisions share its title; answer it in its file or with ns decide <id>\n' >&2
    return 1
  fi
  [ "$rc" -ne 0 ] || ns_decisions_build "$ns" || :
  return "$rc"
}

# _ns_decision_import <ns> — write a file for every bullet below the parking lot's rule and
# print what stays below it: the other text there, then every bullet that was not stored, so the
# parking lot never loses one. The caller holds the lock.
_ns_decision_import() {
  local lot work entry rc=0 stored kept="" count=0
  lot="$(ns_layout_path "$1" parking-lot)" || return 1
  [ -f "$lot" ] && [ ! -L "$lot" ] || return 0
  work="$(_ns_decision_entries "$lot")" || return 1
  while IFS= read -r -d '' entry || [ -n "$entry" ]; do
    [ -n "$entry" ] || continue
    stored=0
    _ns_decision_store "$1" "$entry" || stored=$?
    case "$stored" in
      0) ;;
      3)
        count=$((count + 1))
        if [ -n "$kept" ]; then kept="$kept"$'\n'"$entry"; else kept="$entry"; fi
        ;;
      *) rc=1; break ;;
    esac
  done <"$work/entries"
  awk '/^\(empty/ { next } /^[[:space:]]*$/ { gap = 1; next } { if (gap && n) print ""; gap = 0; n = 1; print }' "$work/left"
  if [ -n "$kept" ]; then
    [ ! -s "$work/left" ] || printf '\n'
    printf '%s\n' "$kept"
    printf 'ns: %s parking-lot bullet(s) stay in the parking lot: no title, or an answer to a title two open decisions share; answer them in their files or with ns decide <id>\n' "$count" >&2
  fi
  rm -rf "$work" || :
  return "$rc"
}

# _ns_parking_dir_fresh <dir> <cache> — status 0 when <dir> is absent or the cache is newer than
# the folder and every decision file in it.
_ns_parking_dir_fresh() {
  local dir="$1" cache="$2" f
  [ -n "$dir" ] && [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  [ "$cache" -nt "$dir" ] || return 1
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    [ "$cache" -nt "$f" ] || return 1
  done
  return 0
}

# _ns_parking_fresh <run-dir> <project-dir> <cache> <parking-lot> — status 0 when the bullet copy
# is a regular file newer than the parking lot and both decision folders.
_ns_parking_fresh() {
  local cache="$3"
  # Strictly newer, as the folders are: a lot rewritten within the cache's second is stale.
  [ "$cache" -nt "$4" ] || return 1
  [ -f "$cache" ] && [ ! -L "$cache" ] || return 1
  _ns_parking_dir_fresh "$1" "$cache" || return 1
  _ns_parking_dir_fresh "$2" "$cache" || return 1
  return 0
}

# _ns_parking_bullet <file> — one decision file as the bullet a parking-lot reader expects.
# An open decision has no disposition. An approved or follow-up one ends
# ` · answered by <by>: …`, a rejected one ` · rejected-because …`, an ignored one ` · ignored`.
# A disposition already in the prose is left as it is. A notice asks nothing, so it is not a bullet.
_ns_parking_bullet() {
  local file="$1" status by answered body
  _ns_record_is_notice "$file" && return 0
  status="$(ns_record_header_get "$file" status)"
  by="$(ns_record_header_get "$file" by)"
  answered="$(ns_record_header_get "$file" answered)"
  body="$(ns_record_header_body "$file")"
  [ -n "$body" ] || return 0
  printf '%s\n' "$body" | NS_PARK_STATUS="$status" NS_PARK_BY="$by" \
    NS_PARK_ANSWERED="$answered" NS_PARK_SEP="$_NS_DECISION_SEP" \
    NS_PARK_NAMES="${NS_REVIEW_DISPOSITIONS-}" awk '
    function marker(s) { return s ~ /^ *(- )?(\*\*)?(Default|Rollback):/ }
    function disposed(s,    low, i, parts, name) {
      low = tolower(s)
      parts = split(ENVIRON["NS_PARK_NAMES"], name, "|")
      for (i = 1; i <= parts; i++)
        if (name[i] != "" && index(low, tolower(ENVIRON["NS_PARK_SEP"] name[i])) > 0) return 1
      return 0
    }
    BEGIN {
      sep = ENVIRON["NS_PARK_SEP"]
      status = ENVIRON["NS_PARK_STATUS"]
      by = ENVIRON["NS_PARK_BY"]
      answered = ENVIRON["NS_PARK_ANSWERED"]
    }
    {
      line = $0
      sub(/\r$/, "", line)
      if (NR == 1) {
        if (line ~ /^# /) sub(/^# /, "", line)
        sub(/^ +/, "", line)
        sub(/ +$/, "", line)
        title = line
        next
      }
      if (marker(line)) { markers[++nm] = line; next }
      if (line == "") next
      if (prose == "") prose = line
      else prose = prose " " line
    }
    END {
      if (title == "") exit
      if (status != "approved" && status != "follow-up" && status != "rejected" && status != "ignored")
        status = "open"
      suffix = ""
      if (status != "open" && !disposed(prose)) {
        if (status == "approved" || status == "follow-up") {
          suffix = sep "answered by"
          if (by != "") suffix = suffix " " by
          suffix = suffix ":"
          if (answered != "") suffix = suffix " " answered
        } else if (status == "rejected") {
          suffix = sep "rejected-because"
          if (answered != "") suffix = suffix " " answered
        } else suffix = sep "ignored"
      }
      printf "- %s", title
      if (prose != "") printf "%s%s", sep, prose
      if (suffix != "") printf "%s", suffix
      printf "\n"
      for (i = 1; i <= nm; i++) printf "%s\n", markers[i]
    }
  '
}

# _ns_parking_bullets <dir> — every decision file as a bullet, created time then path.
_ns_parking_bullets() {
  local dir="$1" f created row path
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  {
    for f in "$dir"/*.md; do
      [ -f "$f" ] && [ ! -L "$f" ] || continue
      created="$(ns_record_header_get "$f" created 2>/dev/null || true)"
      created="${created//$'\t'/ }"
      printf '%s\t%s\n' "$created" "$f"
    done
  } | LC_ALL=C sort -t $'\t' -k1,1 -k2,2 | while IFS= read -r row; do
    path="${row#*$'\t'}"
    [ -n "$path" ] || continue
    _ns_record_is_notice "$path" && continue
    _ns_parking_bullet "$path" || true
    printf '\n'
  done
  return 0
}

# _ns_parking_write <run-dir> <project-dir> <cache> <parking-lot> — write the bullet copy beside
# the cache and move it into place. A bullet on the parking lot that has no file yet is in it too.
# Either directory may be empty: the project inbox is read with the run's.
_ns_parking_write() {
  local cache="$3" tmp parent work
  parent="${cache%/*}"
  [ -n "$parent" ] && [ "$parent" != "$cache" ] || return 1
  mkdir -p "$parent" || return 1
  tmp="$cache.tmp.$$"
  {
    printf '%s\n' '# Decisions' '' '---' ''
    [ -z "$1" ] || _ns_parking_bullets "$1"
    [ -z "$2" ] || _ns_parking_bullets "$2"
    if [ -f "$4" ] && [ ! -L "$4" ] && work="$(_ns_decision_entries "$4")"; then
      cat "$work/filed"
      rm -rf "$work"
    fi
  } >"$tmp" || { rm -f "$tmp"; return 1; }
  mv "$tmp" "$cache" || { rm -f "$tmp"; return 1; }
}

# ns_parking_entries <var> <ns> — the path of the bullets the parking-lot readers use.
# Decision files, the run's and the project inbox's, are written out as those bullets, into
# run/.parking-entries, unless that copy is newer than both folders and every decision file.
# With neither folder the path is the parking lot. This does not take the site lock: a reader
# may already hold it.
ns_parking_entries() {
  local pe_var="$1" pe_ns="$2" pe_dir="" pe_proj="" pe_cache pe_lot
  ns_layout_set pe_lot "$pe_ns" parking-lot || return 1
  if ns_layout_set pe_dir "$pe_ns" parked && [ -d "$pe_dir" ] && [ ! -L "$pe_dir" ]; then
    :
  else
    pe_dir=""
  fi
  if ns_layout_set pe_proj "$pe_ns" project-decisions && [ -d "$pe_proj" ] && [ ! -L "$pe_proj" ]; then
    :
  else
    pe_proj=""
  fi
  if [ -z "$pe_dir" ] && [ -z "$pe_proj" ]; then
    printf -v "$pe_var" '%s' "$pe_lot"
    return 0
  fi
  if ! ns_layout_set pe_cache "$pe_ns" parking-entries || [ -L "$pe_cache" ]; then
    printf -v "$pe_var" '%s' "$pe_lot"
    return 0
  fi
  if ! _ns_parking_fresh "$pe_dir" "$pe_proj" "$pe_cache" "$pe_lot"; then
    if ! _ns_parking_write "$pe_dir" "$pe_proj" "$pe_cache" "$pe_lot"; then
      if [ ! -f "$pe_cache" ] || [ -L "$pe_cache" ]; then
        printf -v "$pe_var" '%s' "$pe_lot"
        return 0
      fi
    fi
  fi
  printf -v "$pe_var" '%s' "$pe_cache"
}

# ns_parking_add <ns> <bullet> — park one bullet. A layout with no parked path appends it to the
# parking lot. Otherwise it is a decision file.
ns_parking_add() {
  local ns="${1-}" bullet="${2-}" lot dir
  [ -n "$ns" ] && [ -n "$bullet" ] || return 1
  dir="$(ns_layout_path "$ns" parked 2>/dev/null)" || dir=""
  if [ -z "$dir" ]; then
    ns_layout_set lot "$ns" parking-lot || return 1
    mkdir -p "${lot%/*}" || return 1
    [ ! -L "$lot" ] || return 1
    printf '%s\n' "$bullet" >>"$lot"
    return 0
  fi
  ns_decision_park "$ns" "$bullet"
}

# ns_decision_ignore_open <ns> <text> — set status to ignored on every open decision whose body
# contains the text. A missing decisions folder is nothing to do. Best effort: a lock that is
# already held leaves the files as they are.
ns_decision_ignore_open() {
  local ns="${1-}" text="${2-}" dir f
  [ -n "$text" ] || return 0
  dir="$(ns_layout_path "$ns" parked 2>/dev/null)" || return 0
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  ns_lock "$ns" || return 0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    [ "$(ns_record_header_get "$f" status)" = open ] || continue
    ns_record_header_body "$f" | grep -qF -- "$text" || continue
    ns_record_header_set "$f" status ignored || true
  done
  ns_unlock "$ns" || :
  return 0
}
