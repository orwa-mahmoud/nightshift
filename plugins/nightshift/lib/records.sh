#!/usr/bin/env bash
# records.sh — the header of a record file, and the prose after it.
#
# A record starts with two fence lines, and the first of them is the first line of the file.
# Between them each field is one `key: value` line, or `key:` when the value is empty. The value
# is everything after the first colon and space, so a colon inside the value stays part of it.
# Nothing is nested, listed or quoted. The prose after the closing fence is the body. A file
# that does not open and close that way has no header, so every key is empty and so is the body.
# The first field of a key is the one that is read and written.

# The programs this module runs sit beside it.
_ns_records_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_records_dir" != "${BASH_SOURCE[0]}" ] || _ns_records_dir=.

# _ns_record_header_awk <op> <file> <key> <value> — run record-header.awk. The key and the value
# are given to awk in the environment, so a backslash in them stays a backslash. Status 2 when a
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
    LC_ALL=C awk -v op="$op" -v ended="$ended" -f "$_ns_records_dir/record-header.awk" "$file"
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
