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

# _ns_run_page_epoch <ns> — the first usage mark, else the policy createdAt.
_ns_run_page_epoch() {
  local marks="" line="" epoch="" policy="" stamp=""
  if marks="$(ns_usage_dir "$1")" && [ -f "$marks/marks.tsv" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
      epoch="${line%%[$'\t\r']*}"
      case "$epoch" in '' | *[!0-9]*) continue ;; esac
      printf '%s' "$epoch"
      return 0
    done <"$marks/marks.tsv" || true
  fi
  ns_layout_set policy "$1" shift-policy && [ -f "$policy" ] || return 0
  stamp="$(sed -n 's/.*"createdAt"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$policy" | head -n 1)"
  [ -n "$stamp" ] || return 0
  epoch="$(date -j -u -f '%Y-%m-%dT%H:%M:%SZ' "$stamp" +%s 2>/dev/null || date -u -d "$stamp" +%s 2>/dev/null)" || return 0
  case "$epoch" in '' | *[!0-9]*) return 0 ;; esac
  printf '%s' "$epoch"
}

# ns_run_page_write <ns> — write the selected run's overview. Status 0 when nothing is written.
ns_run_page_write() {
  local ns="${1-}" workspace run run_rel page from draft
  local punch="" shift="" name="" state="" epoch="" started="" ended="" branch="" bf=""
  local receipts="" rel="" park="" entries="" snag="" morning="" mfile="" plan="" key=""
  local states="" rows="" decisions="" records="" state_s="" label="" id="" cell="" base=""
  local done=0 total=0
  ns="${ns%/}"
  case "$ns" in */.nightshift) ;; *) return 0 ;; esac
  workspace="${ns%/.nightshift}"
  ns_layout_run_set run "$ns" || return 0
  ns_layout_helper_field "$ns" "$run" parent >/dev/null && return 0
  run_rel="$(ns_layout_run_dir "$ns" "$run")" || return 0
  [ -d "$ns/$run_rel" ] && [ ! -L "$ns/$run_rel" ] || return 0
  ns_layout_set page "$ns" run-page || return 0
  case "$page" in "$ns/$run_rel"/*) ;; *) return 0 ;; esac
  from="${page%/*}"
  [ -d "$from" ] && [ ! -L "$from" ] || return 0
  if [ -L "$page" ] || { [ -e "$page" ] && [ ! -f "$page" ]; }; then return 0; fi
  state="$(ns_status_run_state "$ns")"
  epoch="$(_ns_run_page_epoch "$ns" || true)"
  [ -z "$epoch" ] || started="$(ns_local_time "$epoch" || true)"
  ended="$(ns_ended_field "$workspace" endedAt || true)"
  ended="${ended%$'\r'}"
  case "$ended" in '' | *[!0-9]*) ended="" ;; *) ended="$(ns_local_time "$ended" || true)" ;; esac
  if ns_layout_set bf "$ns" run-branch && [ -f "$bf" ]; then
    IFS= read -r branch <"$bf" || :
    branch="${branch%$'\r'}"
  fi
  [ -n "$branch" ] || branch="$(ns_shift_worktree_field "$workspace" branch 2>/dev/null || true)"
  if ns_layout_set punch "$ns" punch-list && [ -f "$punch" ]; then
    shift="$(ns_shift_name "$punch" || true)"
  fi
  name="${shift:-$run}"
  receipts="$(ns_receipts_dir "$workspace" 2>/dev/null || true)"
  if [ -n "$receipts" ] && [ -d "$receipts" ]; then
    rel="$(ns_relative_path "$from" "$receipts/x")"
    rel="${rel%/*}/"
    morning="$(ns_receipts_morning_names "$receipts" | tail -n 1 || true)"
  fi
  if [ -n "$punch" ] && [ -f "$punch" ]; then
    states="$(ns_item_states "$punch" || true)"
    while IFS=$'\t' read -r state_s label id || [ -n "$state_s" ]; do
      [ -n "$label" ] || continue
      total=$((total + 1))
      [ "$state_s" = ticked ] && done=$((done + 1))
      cell=""
      base="$(ns_receipt_base "$workspace" "$label" "$id" || true)"
      if [ -n "$rel" ] && [ -n "$base" ] && [ -f "$receipts/$base.md" ]; then
        cell="$(ns_receipt_cell "$receipts" "$base.md")"
        cell="${cell//.\//$rel}"
      fi
      rows="${rows:+$rows$'\n'}$(printf '| %s | %s | %s |' "${label//|/\\|}" "${state_s//|/\\|}" "${cell//|/\\|}")"
    done <<EOF || true
$states
EOF
  fi
  ns_layout_set park "$ns" parking-lot || park=""
  if ns_parking_entries entries "$ns"; then decisions="$(ns_open_entries "$entries" "$NS_REVIEW_DISPOSITIONS" || true)"; fi
  ns_layout_set snag "$ns" snag-log || snag=""
  [ -z "$morning" ] || mfile="$receipts/$morning"
  if [ -n "$shift" ]; then
    key="$(ns_receipt_slug "$shift" || true)"
    [ -n "$key" ] && plan="$(ns_plan_record_file "$ns" "$key" 2>/dev/null)" || plan=""
  fi
  set -- "$receipts/README.md" Receipts "$park" "Parking lot" "$snag" "Snag log" \
    "$mfile" "Morning page" "$plan" "Plan record"
  while [ $# -ge 2 ]; do
    if [ -n "$1" ] && [ -f "$1" ]; then
      records="${records:+$records$'\n'}- [$2]($(ns_relative_path "$from" "$1"))"
    fi
    shift 2
  done
  draft="$page.$$"
  {
    printf '%s\n' "# $name" "" "- State: $state"
    [ -z "$started" ] || printf '%s\n' "- Started: $started"
    [ -z "$ended" ] || printf '%s\n' "- Ended: $ended"
    [ -z "$branch" ] || printf '%s\n' "- Branch: $branch"
    [ -z "$punch" ] || [ ! -f "$punch" ] || printf '%s\n' "- Items: $done done, $total total"
    if [ -n "$rows" ]; then
      printf '\n## Items\n\n'
      printf '%s\n' '| Item | State | Receipt |' '| --- | --- | --- |' "$rows"
    fi
    if [ -n "$decisions" ]; then
      printf '\n## Open decisions\n\n'
      printf '%s\n' "$decisions"
    fi
    if [ -n "$records" ]; then
      printf '\n## Records\n\n'
      printf '%s\n' "$records"
    fi
  } >"$draft" || { rm -f "$draft"; return 1; }
  [ -s "$draft" ] || { rm -f "$draft"; return 1; }
  mv -f "$draft" "$page" || { rm -f "$draft"; return 1; }
}
