#!/usr/bin/env bash
# record-pages.sh — pages built from the records, for people to read.

# The programs this module runs sit beside it.
_ns_pages_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_pages_dir" != "${BASH_SOURCE[0]}" ] || _ns_pages_dir=.

# _ns_page_put <file> — put the text on stdin into <file>, written aside and moved into place. A
# file whose text is the same is left alone. Status 1 when there is no text or no write.
_ns_page_put() {
  local tmp="$1.$$"
  if ! cat >"$tmp" || [ ! -s "$tmp" ]; then
    rm -f "$tmp"
    return 1
  fi
  if cmp -s "$1" "$tmp"; then rm -f "$tmp"; else mv -f "$tmp" "$1"; fi
}

# ns_history_table <archive-root> — the table of shifts at the top of history-index.md, and a link to
# it from the receipts index of each filed shift. Nothing when there is no history index.
ns_history_table() {
  local f="$1/history-index.md" index link
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  LC_ALL=C awk -f "$_ns_pages_dir/history-table.awk" "$f" | _ns_page_put "$f" || return 1
  while IFS= read -r index; do
    [ -n "$index" ] && ! grep -qF 'history-index.md' "$index" || continue
    link="[All shifts]($(ns_relative_path "${index%/*}" "$f"))"
    awk -v link="$link" 'NR == 1 { print; print ""; print link; next } { print }' "$index" | _ns_page_put "$index" || return 1
  done <<INDEXES
$(find "$1" -type f -path '*/receipts/README.md')
INDEXES
}
