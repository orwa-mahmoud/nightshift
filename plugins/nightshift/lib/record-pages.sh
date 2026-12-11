#!/usr/bin/env bash
# record-pages.sh — pages built from the records, for people to read.

# The programs this module runs sit beside it.
_ns_pages_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_pages_dir" != "${BASH_SOURCE[0]}" ] || _ns_pages_dir=.
case "$_ns_pages_dir" in /*) _ns_pages_abs="$_ns_pages_dir" ;; *) _ns_pages_abs="$PWD/$_ns_pages_dir" ;; esac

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
    if [ -z "$index" ] || grep -qF 'history-index.md' "$index"; then continue; fi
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
  # The run's own plan record; a plan still staged, as a team's shared plan is, keeps it beside it.
  ns_layout_set plan "$ns" run-plan-record && [ -f "$plan" ] || plan=""
  if [ -z "$plan" ] && [ -n "$shift" ]; then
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

# What a decisions page opens with.
_NS_DECISIONS_HEAD="Answer a decision in its own file, or with \`ns decide\`."

# _ns_decision_rows <folder> <run|project> <decision|notice> <path>… — the table rows for the records
# under those paths. decision is the decisions table. notice is the information table.
_ns_decision_rows() {
  local page="$2" mode="$3"
  ( cd "$1" && shift 3 && find "$@" -type f \( -path '*receipts/*-????.md' -o -path '*inbox/decisions/*.md' \
    -o -name parking-lot.md \) 2>/dev/null | LC_ALL=C sort |
    LC_ALL=C awk -v page="$page" -v mode="$mode" -f "$_ns_pages_abs/decisions-table.awk" )
}

# ns_decision_page <ns> — the selected run's parking lot as a table of its decisions. A bullet someone
# typed below the rule becomes a decision file first; any other text there stays. Nothing when no run
# is selected.
ns_decision_page() {
  local ns="$1" run lot dir left="" rows notes rc=0 root
  ns_layout_run_set run "$ns" && ns_layout_set lot "$ns" parking-lot && ns_layout_set dir "$ns" parked || return 0
  [ ! -L "$lot" ] && { [ -f "$lot" ] || [ -d "$dir" ]; } || return 0
  # Only the import holds the lock: a second park waits for no page.
  ns_lock "$ns" || return 1
  left="$(_ns_decision_import "$ns")" || rc=1
  ns_unlock "$ns" || :
  if [ "$rc" -eq 0 ]; then
    root="${lot%/inbox/*}"
    rows="$(_ns_decision_rows "$root" run decision receipts inbox/decisions)"
    notes="$(_ns_decision_rows "$root" run notice receipts inbox/decisions)"
    {
      printf '# Parking lot\n\n%s A bullet below the line becomes a decision.\n\n' "$_NS_DECISIONS_HEAD"
      if [ -n "$rows" ]; then
        printf '%s\n' '| Decision | Status | Item | By | Date |' '| --- | --- | --- | --- | --- |' "$rows" ''
      fi
      if [ -n "$notes" ]; then
        printf '%s\n' '## Information' '' '| Notice | During | Date |' '| --- | --- | --- |' "$notes" ''
      fi
      printf '%s\n' '---'
      [ -z "$left" ] || printf '\n%s\n' "$left"
    } | _ns_page_put "$lot" || rc=1
  fi
  return "$rc"
}

# ns_decisions_build <ns> — the run's decisions page, then the project's: every decision of every
# run, live and filed. It reads every filed shift, so the pulse never calls it.
ns_decisions_build() {
  local ns="$1" index root rows
  ns_layout_set index "$ns" decision-index && [ ! -L "$index" ] || return 0
  ns_decision_page "$ns" || return 1
  root="$(ns_archive_root "${ns%/.nightshift}")" || return 1
  # The project inbox holds decisions a finished run carried forward. It is absent until one does.
  set -- runs "${root#"$ns"/}"
  if [ -d "$ns/inbox" ] && [ ! -L "$ns/inbox" ]; then
    set -- "$@" inbox
  fi
  rows="$(_ns_decision_rows "$ns" project decision "$@")"
  [ -n "$rows" ] || return 0
  {
    printf '# Decisions\n\n%s\n\n' "$_NS_DECISIONS_HEAD"
    printf '%s\n' '| Decision | Shift | Status | Item | By | Date |' '| --- | --- | --- | --- | --- | --- |' "$rows"
  } | _ns_page_put "$index"
}
