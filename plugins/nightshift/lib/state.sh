#!/usr/bin/env bash
# Nightshift runtime state: rules, punch-list counts, schema, retention, watch-reason.

# The owner's rules file is the one copy of every knob: .nightshift/rules.json — nightshift's
# whole life lives in nightshift's folder, and deleting the folder deletes all of it. Hooks
# read the file directly — a change applies from the next tool call. An env var of the
# matching name, when set, overrides the file for the session: the test suite's lever and the
# power user's per-session exception, never a second copy the owner maintains.
# rule <project-dir> <file-key> <env-value> — prints the effective value ('' = default).
rule() {
  if [ -n "$3" ]; then printf '%s' "$3"; return; fi
  local f
  ns_layout_set f "$1/.nightshift" rules
  [ -f "$f" ] || return 0
  ns_rules_get "$f" "$2"
}

# ns_receipts <project-dir> <field> — one field of the receipts block, or empty.
ns_receipts() {
  ns_policy_pref "$1" receipts "$2"
}

# ns_receipts_enabled <project-dir> — status 0 unless the owner turned receipts off.
ns_receipts_enabled() {
  [ "$(ns_receipts "$1" enabled)" != false ]
}

# ns_receipts_dir <project-dir> — the folder that holds the index, morning page, and item files.
ns_receipts_dir() {
  ns_layout_path "$1/.nightshift" receipts
}

# ns_receipt_slug <title> — title lowercased, non-alphanumerics collapsed to one -, trimmed, 60.
ns_receipt_slug() {
  printf '%s' "$1" | LC_ALL=C awk -f "$NS_STATE_LIB/state-receipt-slug.awk"
}

# ns_receipt_nn <label> — the item number as written: leading digits, or a letter+digits id.
ns_receipt_nn() {
  printf '%s' "$1" | LC_ALL=C awk -f "$NS_STATE_LIB/state-receipt-nn.awk"
}

# ns_receipt_title <label> — the words after the written number, for the slug. The number may be
# followed by `.`, `)`, `:`, an em or en dash, or a hyphen with space around it.
ns_receipt_title() {
  local t="$1" re dashes=$'\xe2\x80\x94|\xe2\x80\x93'
  for re in '^[0-9]+[.):][[:space:]]*' "^[0-9]+[[:space:]]*($dashes)[[:space:]]*" '^[0-9]+[[:space:]]+-[[:space:]]+'; do
    if [[ $t =~ $re ]]; then
      t="${t:${#BASH_REMATCH[0]}}"
      break
    fi
  done
  re='^[A-Za-z]+[0-9]+[[:space:]]+'
  [[ ! $t =~ $re ]] || t="${t:${#BASH_REMATCH[0]}}"
  printf '%s' "$t"
}

# ns_receipt_basename <label> — NN-slug, no suffix.
ns_receipt_basename() {
  local label="$1" nn title slug
  # A leftover `- [x]` from a ticked line must not become an `x-` sidecar file.
  label="$(printf '%s' "$label" | sed 's/^- \[[xX -]\][[:space:]]*//; s/^\*\*//; s/\*\*$//')"
  nn="$(ns_receipt_nn "$label")"
  title="$(ns_receipt_title "$label")"
  [ -n "$title" ] || title="$label"
  if [ -n "$nn" ] && [ "$title" = "$label" ]; then
    printf '%s' "$nn"
    return 0
  fi
  slug="$(ns_receipt_slug "$title")"
  if [ -n "$nn" ] && [ -n "$slug" ]; then
    printf '%s-%s' "$nn" "$slug"
  elif [ -n "$slug" ]; then
    printf '%s' "$slug"
  else
    printf '%s' "$(ns_receipt_slug "$label")"
  fi
}

# ---------------------------------------------------------------------------------------------
# Item identity
#
# An item's number keeps its place in the list and its id keeps its identity. The first time the
# shift policy is recorded, every item without an id gets one as a trailing comment on its own
# line: `- [ ] **3. Fix the resolver.** <!-- id: k7q2 -->`. The owner may renumber, reorder or
# retitle items between shifts; the receipt and its history follow the id. Every reader of an
# item's label goes through state-item.awk, so the comment is never part of a label.

# The awk programs beside this file, one per reader. state-item.awk holds the functions every item
# reader shares, and state-order-key.awk the item-order key of one name as four tab-separated
# fields for the receipt orderings; each runs as the first -f of the programs that use it.
NS_STATE_LIB="${BASH_SOURCE[0]%/*}"
[ "$NS_STATE_LIB" != "${BASH_SOURCE[0]}" ] || NS_STATE_LIB=.
NS_STATE_ITEM_AWK="$NS_STATE_LIB/state-item.awk"
NS_STATE_ORDER_KEY_AWK="$NS_STATE_LIB/state-order-key.awk"

# ns_item_rows <punch-list> [open|ticked|stopped|all] — `<label>\t<id>` for each top-level item
# under `## Items` that has a label, list order. The id is empty for an item that has none. A ticked
# item is `[x]`; a stopped one, closed at its hard budget without being done, is `[-]`.
ns_item_rows() {
  ns_items_section "$1" 2>/dev/null | awk -v want="${2:-all}" -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-item-rows.awk"
}

# ns_item_states <punch-list> — `<open|ticked|stopped>\t<label>\t<id>` for each top-level item under
# `## Items` that has a label, list order.
ns_item_states() {
  ns_items_section "$1" 2>/dev/null | awk -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-item-states.awk"
}

# ns_item_ids <punch-list> — every id the list's items carry, one per line.
ns_item_ids() {
  ns_items_section "$1" 2>/dev/null | awk -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-item-ids.awk"
}

# ns_item_title_for <punch-list> <id> — the whole title of the item carrying that id: its bold text,
# or the line after its checkbox, without the id comment.
ns_item_title_for() {
  local line box='^- \[[ xX-]\][[:space:]]*' tail="[[:space:]]*<!--[[:space:]]*id:[[:space:]]*$2[[:space:]]*-->[[:space:]]*\$"
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%$'\r'}"
    [[ $line =~ $box ]] || continue
    [[ $line =~ $tail ]] || continue
    line="${line:0:$((${#line} - ${#BASH_REMATCH[0]}))}"
    [[ $line =~ $box ]] && line="${line:${#BASH_REMATCH[0]}}"
    if [ "${line#\*\*}" != "$line" ]; then
      line="${line#\*\*}"
      line="${line%%\*\**}"
    fi
    printf '%s' "${line%"${line##*[![:space:]]}"}"
    return 0
  done <<EOF
$(ns_items_section "$1" 2>/dev/null)
EOF
}

# ns_item_evidence_asked <punch-list> <label> — status 0 when that item carries an `Evidence:` line.
ns_item_evidence_asked() {
  ns_items_section "$1" 2>/dev/null | awk -v want="$2" -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-item-evidence-asked.awk"
}

# ns_item_order_notice <punch-list> <label> — the reminder an item gets at its start when its text
# says it comes after other items: that line, quoted, and which of those items are still open. A
# reminder only; nothing is held. Nothing for an item with no such line.
ns_item_order_notice() {
  local open
  open="$(ns_item_rows "$1" open | cut -f1 | sed -n 's/^\([0-9][0-9]*\)\..*/\1/p' | tr '\n' ' ')"
  ns_punch_item "$1" "$2" | awk -v open="$open" -f "$NS_STATE_LIB/state-item-order.awk"
}

# ns_item_id_for <punch-list> <label> — the id of the first item with that label, or nothing.
ns_item_id_for() {
  ns_items_section "$1" 2>/dev/null | awk -v want="$2" -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-item-id-for.awk"
}

# ns_item_id_used <nightshift-dir> <id> [taken] — status 0 when the id is in `taken`, is carried by
# an archived list or receipt, or already names a receipt file, so an id means one item for as
# long as the history is kept.
ns_item_id_used() {
  local ns="$1" id="$2" archive receipts
  case " ${3:-} " in *" $id "*) return 0 ;; esac
  ns_layout_set archive "$ns" archive
  ns_layout_set receipts "$ns" receipts
  grep -rqsF -- "id: $id " "$archive" "$receipts" && return 0
  [ -n "$(find "$receipts" "$archive" \( -name "$id.md" -o -name "$id-*.md" -o -name "*-$id.md" \) -print 2>/dev/null | head -n1)" ]
}

# ns_item_new_id <nightshift-dir> [taken] — a fresh id: a letter, then three letters or digits, that
# ns_item_id_used does not know.
ns_item_new_id() {
  local ns="$1" taken="${2:-}" id tries=0
  while [ "$tries" -lt 64 ]; do
    tries=$((tries + 1))
    id="$(od -An -N4 -tu1 /dev/urandom 2>/dev/null | awk -f "$NS_STATE_LIB/state-item-new-id.awk")" || return 1
    [ "${#id}" -eq 4 ] || return 1
    ns_item_id_used "$ns" "$id" "$taken" && continue
    printf '%s' "$id"
    return 0
  done
  return 1
}

# ns_punch_assign_ids <punch-list> <nightshift-dir> — give every item under `## Items` that has no
# id a new one. Items that carry one keep it, so running this again changes nothing.
ns_punch_assign_ids() {
  local list="$1" ns="$2" need taken ids="" id tmp
  [ -f "$list" ] && [ ! -L "$list" ] || return 0
  need="$(awk -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-punch-assign-ids-1.awk" "$list")" || return 1
  [ "$need" -gt 0 ] || return 0
  taken="$(ns_item_ids "$list" | paste -sd' ' -)"
  while [ "$need" -gt 0 ]; do
    id="$(ns_item_new_id "$ns" "$taken $ids")" || return 1
    ids="$ids $id"
    need=$((need - 1))
  done
  tmp="$list.ids.$$"
  awk -v ids="$ids" -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-punch-assign-ids-2.awk" "$list" >"$tmp" || { rm -f "$tmp"; return 1; }
  mv "$tmp" "$list" || { rm -f "$tmp"; return 1; }
}

# ns_receipt_want <project-dir> <label> <id> — the name an item's receipt carries: its number,
# two digits at least, or its place in the list when the title has none; then its title; then its
# id. `03-fix-the-resolver-k7q2`. A label that is only a code, such as P03, takes the words of the
# item's whole title.
ns_receipt_want() {
  local project="$1" label="$2" id="$3" punch nn title full slug out=""
  punch="$(ns_layout_path "$project/.nightshift" punch-list)"
  nn="$(ns_receipt_nn "$label")"
  title="$(ns_receipt_title "$label")"
  if [ -n "$nn" ] && [ "$title" = "$label" ]; then
    full="$(ns_item_title_for "$punch" "$id")"
    title="$(ns_receipt_title "$full")"
    [ "$title" != "$full" ] || title=""
  fi
  if [ -z "$nn" ]; then
    nn="$(ns_item_rows "$punch" | awk -F'\t' -v want="$label" '$1 == want { print NR; exit }')"
  fi
  case "$nn" in
    '' | *[!0-9]*) ;;
    *) nn="$(printf '%02d' "$((10#$nn))")" ;;
  esac
  slug="$(ns_receipt_slug "$title")"
  [ -z "$nn" ] || out="$nn"
  [ -z "$slug" ] || out="${out:+$out-}$slug"
  printf '%s' "${out:+$out-}$id"
}

# ns_receipt_find_id <receipts-dir> <id> — the receipt an id already names: `<NN>-<slug>-<id>.md`,
# or the `<id>.md` and `<id>-<slug>.md` names earlier versions gave it. Nothing when there is none.
ns_receipt_find_id() {
  local f
  for f in "$1"/*-"$2".md "$1/$2.md" "$1/$2"-*.md; do
    { [ -f "$f" ] && [ ! -L "$f" ]; } || continue
    printf '%s' "$f"
    return 0
  done
}

# ns_receipt_legacy_file <receipts-dir> <label> — a receipt named by label before items had ids:
# `NN-slug.md`, or the bare `NN.md` a dash-numbered title was once cut down to. Nothing when neither
# is there.
ns_receipt_legacy_file() {
  local f nn
  f="$1/$(ns_receipt_basename "$2").md"
  if [ "$f" != "$1/.md" ] && [ -f "$f" ] && [ ! -L "$f" ]; then
    printf '%s' "$f"
    return 0
  fi
  nn="$(ns_receipt_nn "$2")"
  f="$1/$nn.md"
  if [ -n "$nn" ] && [ -f "$f" ] && [ ! -L "$f" ]; then
    printf '%s' "$f"
  fi
}

# ns_receipt_base <project-dir> <label> [id] — the item's receipt file stem under receipts/. An item
# with an id keeps the file that id already names, else an earlier shift's receipt found by its
# label, else a new `<NN>-<slug>-<id>`; an item without one is its label's `NN-slug`. With no id
# argument the id is looked up in the punch list by label. Reading a name never renames anything:
# ns_receipts_rename moves a receipt to the name its item carries now.
ns_receipt_base() {
  local project="$1" label="$2" id="${3-}" dir legacy f
  [ $# -ge 3 ] || id="$(ns_item_id_for "$(ns_layout_path "$project/.nightshift" punch-list)" "$label")"
  legacy="$(ns_receipt_basename "$label")"
  dir="$(ns_receipts_dir "$project")"
  f=""
  [ -z "$id" ] || f="$(ns_receipt_find_id "$dir" "$id")"
  [ -n "$f" ] || f="$(ns_receipt_legacy_file "$dir" "$label")"
  if [ -n "$f" ]; then
    f="${f##*/}"
    printf '%s' "${f%.md}"
    return 0
  fi
  if [ -z "$id" ]; then
    printf '%s' "$legacy"
    return 0
  fi
  ns_receipt_want "$project" "$label" "$id"
}

# ns_receipts_rename <project-dir> — move each live receipt of an item with an id to the name the
# item carries now, so a reordered, renumbered or retitled item's receipt follows it and the folder
# reads in item order. A name another file already holds is never overwritten, a receipt keeps its
# modification time, and archived receipts keep the names they were filed under.
ns_receipts_rename() {
  local project="$1" punch dir label id f want rc=0
  ns_layout_set punch "$project/.nightshift" punch-list
  dir="$(ns_receipts_dir "$project")"
  { [ -f "$punch" ] && [ -d "$dir" ] && [ ! -L "$dir" ]; } || return 0
  while IFS=$'\t' read -r label id || [ -n "$label" ]; do
    { [ -n "$label" ] && [ -n "$id" ]; } || continue
    f="$(ns_receipt_find_id "$dir" "$id")"
    [ -n "$f" ] || f="$(ns_receipt_legacy_file "$dir" "$label")"
    [ -n "$f" ] || continue
    want="$dir/$(ns_receipt_want "$project" "$label" "$id").md"
    [ "$f" != "$want" ] || continue
    { [ -e "$want" ] || [ -L "$want" ]; } && continue
    # The evidence folder moves with its receipt, so a name its folder cannot take is not taken.
    if [ -d "${f%.md}" ] && { [ -e "${want%.md}" ] || [ -L "${want%.md}" ]; }; then continue; fi
    ns_receipt_refresh "$f" || { rc=1; continue; }
    if [ -f "$(ns_receipt_session_file "$f")" ]; then
      ns_receipt_store_sessions "$want" "$(ns_receipt_session_data "$f")" || { rc=1; continue; }
    fi
    if mv "$f" "$want"; then
      ns_receipt_forget_sessions "$f" || rc=1
      ns_receipt_evidence_move "$dir" "${f##*/}" "${want##*/}" || rc=1
      ns_receipts_relink "$dir" "${f##*/}" "${want##*/}" || rc=1
    else
      rc=1
    fi
  done <<EOF
$(ns_item_rows "$punch")
EOF
  return "$rc"
}

# ns_receipts_relink <receipts-dir> <old-name> <new-name> — a morning page links each receipt by
# name, and any page in the folder may link a receipt's evidence folder (another item's receipt
# links the architecture snapshot it kept), so after a rename those links follow the new names.
ns_receipts_relink() {
  local page rc=0
  for page in "$1"/morning-*.md; do
    if [ ! -f "$page" ] || [ -L "$page" ]; then continue; fi
    _ns_replace_links "$page" "(./$2)" "(./$3)" || rc=1
  done
  for page in "$1"/*.md; do
    if [ ! -f "$page" ] || [ -L "$page" ]; then continue; fi
    _ns_replace_links "$page" "(./${2%.md}/" "(./${3%.md}/" || rc=1
  done
  return "$rc"
}

# _ns_replace_links <file> <old> <new> — replace every literal <old> with <new> in the file, which
# keeps its modification time.
_ns_replace_links() {
  local tmp ref
  grep -qF -- "$2" "$1" || return 0
  tmp="$1.$$"
  ref="$1.mtime.$$"
  touch -r "$1" "$ref" 2>/dev/null || return 1
  if awk -v old="$2" -v new="$3" -f "$NS_STATE_LIB/state-replace-links.awk" "$1" >"$tmp" && mv "$tmp" "$1"; then
    touch -r "$ref" "$1" 2>/dev/null
    rm -f "$ref"
    return 0
  fi
  rm -f "$tmp" "$ref"
  return 1
}

# ns_record_get <file> <key> — one value from a key=value run record, or nothing.
ns_record_get() {
  local line
  { [ -f "$1" ] && [ ! -L "$1" ]; } || return 0
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in "$2="*) printf '%s' "${line#*=}"; return 0 ;; esac
  done <"$1"
}

# ns_record_set <file> <key> <value> — write one value into a key=value run record, keeping the
# others.
ns_record_set() {
  local f="$1" tmp line
  [ ! -L "$f" ] || return 1
  mkdir -p "${f%/*}" 2>/dev/null || return 1
  tmp="$f.$$"
  {
    if [ -f "$f" ]; then
      while IFS= read -r line || [ -n "$line" ]; do
        case "$line" in "$2="*) ;; *) printf '%s\n' "$line" ;; esac
      done <"$f"
    fi
    printf '%s=%s\n' "$2" "$3"
  } >"$tmp" || { rm -f "$tmp"; return 1; }
  mv "$tmp" "$f" || { rm -f "$tmp"; return 1; }
}

# ns_receipt_write_block <receipt> <name> <body-file> — a block the runtime generates in a receipt,
# between `<!-- nightshift:<name> -->` and its closing comment: replaced where it stands, or added
# at the end the first time, so a refresh never draws it twice. The receipt keeps its time.
ns_receipt_write_block() {
  local f="$1" first="<!-- nightshift:$2 -->" last="<!-- /nightshift:$2 -->" body="$3" ref tmp present=0 rc=0
  { [ -f "$f" ] && [ ! -L "$f" ]; } || return 1
  grep -qxF -- "$first" "$f" && present=1
  ref="$f.mtime.$$"
  touch -r "$f" "$ref" 2>/dev/null || return 1
  tmp="$f.block.$$"
  if awk -v first="$first" -v last="$last" -v bodyfile="$body" -v present="$present" -f "$NS_STATE_LIB/state-receipt-write-block.awk" "$f" >"$tmp" && mv "$tmp" "$f"; then
    :
  else
    rm -f "$tmp"
    rc=1
  fi
  touch -r "$ref" "$f" 2>/dev/null || rc=1
  rm -f "$ref"
  return "$rc"
}

# ns_receipt_evidence_dir <receipts-dir> <receipt-name> — an item's evidence folder: the folder named
# after its receipt, beside it, printed only when it is a real folder holding at least one file.
ns_receipt_evidence_dir() {
  local d="$1/${2%.md}"
  { [ -d "$d" ] && [ ! -L "$d" ]; } || return 1
  [ -n "$(find "$d" -type f ! -name '.*' -print 2>/dev/null | head -n1)" ] || return 1
  printf '%s' "$d"
}

# ns_receipt_evidence_move <receipts-dir> <old-name> <new-name> — after a receipt is renamed, carry
# its evidence folder to the new name and repoint the receipt's links into it. The receipt keeps its
# modification time, as every runtime write does.
ns_receipt_evidence_move() {
  local dir="$1" old="${2%.md}" new="${3%.md}" receipt rc=0
  { [ -d "$dir/$old" ] && [ ! -L "$dir/$old" ]; } || return 0
  { [ -e "$dir/$new" ] || [ -L "$dir/$new" ]; } && return 1
  mv "$dir/$old" "$dir/$new" || return 1
  receipt="$dir/$new.md"
  { [ -f "$receipt" ] && [ ! -L "$receipt" ]; } || return 0
  _ns_replace_links "$receipt" "](./$old/" "](./$new/" || rc=1
  _ns_replace_links "$receipt" "]($old/" "]($new/" || rc=1
  return "$rc"
}

# ns_receipt_cell <receipts-dir> <receipt-name> — an index row's Receipt cell: the receipt, and its
# evidence folder when it holds anything.
ns_receipt_cell() {
  printf '[./%s](./%s)' "$2" "$2"
  if ns_receipt_evidence_dir "$1" "$2" >/dev/null; then
    printf ' · [evidence](./%s/)' "${2%.md}"
  fi
}

# ns_receipt_path <project-dir> <label> [id] — the item's file under receipts/.
ns_receipt_path() {
  printf '%s/%s.md' "$(ns_receipts_dir "$1")" "$(ns_receipt_base "$@")"
}

# ns_active_item <project-dir> — the item being worked: the open item whose receipt the model
# wrote last since Start, or the active span or first open item when none was written. The runtime
# keeps a receipt's time when it refreshes it. Ties go to the earlier item. A helper works the one
# item its record names, and its coordinator never takes for its own an item a running helper holds,
# though both write receipts in the same folder.
ns_active_item() {
  local punch dir label id f cand ref active="" current="" best="" best_f="" first="" held mine
  ns_layout_set punch "$1/.nightshift" punch-list
  [ -f "$punch" ] || return 1
  if mine="$(ns_layout_helper_field "$1/.nightshift" "${NIGHTSHIFT_RUN-}" item)"; then
    ns_item_rows "$punch" open | awk -F '\t' -v id="$mine" '$2 == id { printf "%s", $1; exit }'
    return 0
  fi
  held=" $(ns_run_held_items "$1/.nightshift" "${NIGHTSHIFT_RUN-}" | tr '\n' ' ')"
  dir="$(ns_receipts_dir "$1")"
  ref="$(ns_usage_start_ref "$1/.nightshift")"
  if [ -f "$ref" ] && [ ! -L "$ref" ]; then
    active="$(ns_usage_active "$1/.nightshift")"
  else
    ref=""
  fi
  while IFS=$'\t' read -r label id; do
    [ -n "$label" ] || continue
    case "$held" in *" $id "*) [ -z "$id" ] || continue ;; esac
    [ -n "$first" ] || first="$label"
    [ "$label" != "$active" ] || current="$label"
    f=""
    # Inline rather than ns_receipt_find_id: the pulse runs this on every tool call.
    if [ -n "$id" ]; then
      for cand in "$dir"/*-"$id".md "$dir/$id.md" "$dir/$id"-*.md; do
        if [ -f "$cand" ] && [ ! -L "$cand" ]; then
          f="$cand"
          break
        fi
      done
    fi
    # A receipt named by label starts with the item's number; only when one might exist is the
    # exact name worked out, so the pulse that runs this on every tool call stays cheap.
    if [ -z "$f" ] && [[ "$label" =~ ^([0-9]+|[A-Za-z]+[0-9]+) ]]; then
      for cand in "$dir/${BASH_REMATCH[1]}.md" "$dir/${BASH_REMATCH[1]}"-*.md; do
        if [ -f "$cand" ]; then
          f="$dir/$(ns_receipt_basename "$label").md"
          [ -f "$f" ] || f="$dir/${BASH_REMATCH[1]}.md"
          break
        fi
      done
    elif [ -z "$f" ]; then
      f="$dir/$(ns_receipt_basename "$label").md"
    fi
    { [ -f "$f" ] && [ ! -L "$f" ]; } || continue
    [ -z "$ref" ] || [ "$f" -nt "$ref" ] || continue
    if [ -z "$best_f" ] || [ "$f" -nt "$best_f" ]; then
      best="$label"
      best_f="$f"
    fi
  done <<EOF
$(ns_item_rows "$punch" open)
EOF
  printf '%s' "${best:-${current:-$first}}"
}

# ns_receipt_track_label <receipt> <label> — note in the receipt which label it belongs to, and
# record a renumber or retitle once the item's label has moved since. The heading follows when it
# was the old label, and one dated line under it names what the item was called before.
#
# The runtime's writes to a receipt keep its modification time: the time says when the model last
# wrote it, which is how the pulse tells which item is being worked.
ns_receipt_track_label() {
  local f="$1" was tmp ref rc=0
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  was="$(sed -n 's/^<!-- item: \(.*\) -->[[:space:]]*$/\1/p' "$f" | tail -n1)"
  [ "$was" != "$2" ] || return 0
  ref="$f.mtime.$$"
  touch -r "$f" "$ref" 2>/dev/null || return 1
  if [ -z "$was" ]; then
    printf '\n<!-- item: %s -->\n' "$2" >>"$f" || rc=1
  else
    tmp="$f.track.$$"
    if NS_WAS="$was" NS_NOW="$2" NS_DAY="$(date +%Y-%m-%d)" awk -f "$NS_STATE_LIB/state-receipt-track-label.awk" "$f" >"$tmp"; then
      mv "$tmp" "$f" || rc=1
    else
      rm -f "$tmp"
      rc=1
    fi
  fi
  touch -r "$ref" "$f" 2>/dev/null || rc=1
  rm -f "$ref"
  return "$rc"
}

# _ns_session_total <measured> <off> <sum> [missing] — a Sessions total: the sum of what was
# measured, off when the owner turned the measurement off and nothing was measured, unavailable
# otherwise. A sum that leaves out a session which never reported the figure says partial.
_ns_session_total() {
  if [ "$1" -eq 1 ]; then
    if [ "${4:-0}" -eq 1 ]; then
      printf '%s (partial)' "$3"
    else
      printf '%s' "$3"
    fi
  elif [ "$2" -eq 1 ]; then
    printf 'off'
  else
    printf 'unavailable'
  fi
}

# _ns_session_shared <shared> <have> <total-cell> <total> — a total that a shared Cursor turn also
# covers: what the item read on its own, and no figure for its part of the turn.
_ns_session_shared() {
  if [ "$1" -eq 0 ]; then
    printf '%s' "$3"
  elif [ "$2" -eq 1 ] && [ "$4" -gt 0 ]; then
    printf '%s + not attributable' "$3"
  else
    printf 'not attributable'
  fi
}

# _ns_session_dim <column> — the usage dimension behind a session row's token column.
_ns_session_dim() {
  case "$1" in
    0) printf input ;;
    1) printf output ;;
    2) printf cache_write ;;
    3) printf cache_read ;;
    *) printf reasoning ;;
  esac
}

# ns_receipt_turn_words <fields> — a turn's reading as a person reads it: `input 1.2M · output 30.0k`.
ns_receipt_turn_words() {
  local dim v out=""
  for dim in input cache_write cache_read output reasoning; do
    v="$(ns_usage_field "$1" "$dim")" || continue
    [ -n "$v" ] || continue
    out="$out${out:+ · }$(ns_usage_dim_label "$dim") $(ns_usage_scale "$v")"
  done
  printf '%s' "${out:-unavailable}"
}

# ns_receipt_encode <text> / ns_receipt_decode <text> — a value that rides in one session-data
# field: no spaces or tabs, reversible.
ns_receipt_encode() { printf '%s' "$1" | sed 's/%/%25/g; s/ /%20/g; s/	/%09/g'; }
ns_receipt_decode() { printf '%s' "$1" | sed 's/%20/ /g; s/%09/	/g; s/%25/%/g'; }

# ns_session_extra <session-line> <key> — one named field after the seven positional ones, or
# nothing.
ns_session_extra() {
  printf '%s\n' "$1" | awk -v k="$2" '{ for (i = 8; i <= NF; i++) if (index($i, k "=") == 1) { print substr($i, length(k) + 2); exit } }'
}

# ns_session_turns <session-line> — every Cursor turn the session carries, one value per line.
ns_session_turns() {
  printf '%s\n' "$1" | awk '{ for (i = 8; i <= NF; i++) if (index($i, "turn=") == 1) print substr($i, 6) }'
}

# _ns_turn_items_words <encoded-items> — a turn's items as a person reads them: `P02, P03, P04`.
_ns_turn_items_words() {
  local one out=""
  while IFS= read -r one; do
    [ -n "$one" ] || continue
    out="$out${out:+, }$(ns_usage_turn_dec "$one")"
  done < <(printf '%s\n' "$1" | tr ';' '\n')
  printf '%s' "$out"
}

# ns_session_host_words <host/model+host/model> — the hosts a session ran on, as a person reads
# them: `claude · claude-opus-5 + codex · gpt-5.5`.
ns_session_host_words() {
  printf '%s' "$1" | awk -v RS='+' -f "$NS_STATE_LIB/state-session-host-words.awk"
}

# ns_session_ran_words <host/model+host/model> <effort> — host, model and effort for one session.
# A missing model or effort reads unavailable. The effort is whatever was recorded; a model id
# is not read as one.
ns_session_ran_words() {
  printf '%s\t%s\n' "$1" "${2-}" | awk -f "$NS_STATE_LIB/state-session-ran-words.awk"
}

# ns_receipts_ran_line <project> — every receipt session's host, model and effort, first seen,
# joined by `, `. Empty when no session names a host. The effort is the one stored on the
# session, which the launch record supplied when the transcript did not carry one.
ns_receipts_ran_line() {
  local project="$1" dir f line host effort piece seen="" out=""
  dir="$(ns_receipts_dir "$project" 2>/dev/null)" || return 0
  [ -n "$dir" ] && [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    case "${f##*/}" in
      README.md | morning-* | x-* | *.original.md | shift-map.md | architecture.md) continue ;;
    esac
    while IFS= read -r line; do
      [ -n "$line" ] || continue
      host="$(ns_session_extra "$line" host)"
      [ -n "$host" ] || continue
      effort="$(ns_session_extra "$line" effort)"
      piece="$(ns_session_ran_words "$host" "$effort")"
      [ -n "$piece" ] || continue
      case $'\n'"$seen"$'\n' in
        *$'\n'"$piece"$'\n'*) ;;
        *)
          seen="$seen"$'\n'"$piece"
          out="${out:+$out, }$piece"
          ;;
      esac
    done <<EOF
$(ns_receipt_session_data "$f" 2>/dev/null || true)
EOF
  done
  printf '%s' "$out"
}

# ns_receipt_session_file <receipt> — the runtime's session ledger for a live item: under
# .nightshift/receipts/, or under the run folder .nightshift/runs/<run>/receipts/ names, whoever
# writes the receipt. Status 1 for a receipt anywhere else, such as one already filed.
ns_receipt_session_file() {
  local up="${1%/*/*}" ns run="" dir
  if [ "${up##*/}" = .nightshift ]; then
    ns="$up"
    dir="$(ns_layout_path "$ns" item-sessions)" || return 1
  else
    run="${up##*/}"
    ns="${up%/*}"
    [ "${ns##*/}" = runs ] || return 1
    ns="${ns%/*}"
    [ "${ns##*/}" = .nightshift ] && ns_run_name_ok "$run" || return 1
    dir="$(NIGHTSHIFT_RUN="$run" ns_layout_path "$ns" item-sessions)" || return 1
  fi
  printf '%s/%s.tsv' "$dir" "${1##*/}"
}

# ns_receipt_session_data <receipt> — ledger rows, or an older receipt's first runtime section.
# Narrative comments never contribute rows. Once a ledger exists, receipt edits cannot change it.
ns_receipt_session_data() {
  local file
  file="$(ns_receipt_session_file "$1")" || file=""
  if [ -n "$file" ]; then
    [ ! -L "${file%/*}" ] && [ ! -L "${file%/*/*}" ] && [ ! -L "$file" ] && [ ! -L "$file.pending" ] || return 1
    if [ -f "$file.pending" ]; then tail -n +2 "$file.pending"; return; fi
    if [ -f "$file" ]; then cat "$file"; return; fi
  fi
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  awk -f "$NS_STATE_LIB/state-receipt-session-data.awk" "$1"
}

# Existing legacy receipts repositories predate the session ledger's ignore entry.
ns_receipt_ignore_sessions() {
  local ns="${1%/*/*}" ignore
  [ "${ns##*/}" = .nightshift ] || return 0
  [ -d "$(ns_layout_path "$ns" receipts-repo)" ] || return 0
  [ "$(ns_layout_path "$ns" item-sessions)" = "$ns/.item-sessions" ] || return 0
  ignore="$(ns_layout_path "$ns" gitignore)"
  [ ! -L "$ignore" ] || return 1
  grep -qE '^/?\.item-sessions/[[:space:]]*$' "$ignore" 2>/dev/null && return 0
  printf '\n.item-sessions/\n' >>"$ignore"
}

# ns_receipt_anchor_run_ignore <state-dir> — the receipts repository leaves out only the live
# runtime folder. A bare `run/` line matches at every depth and would also leave out the run records
# each archived shift files under its own folder, so it is rewritten as `/run/`. Status 1 when the
# ignore file is a symlink or cannot be rewritten.
ns_receipt_anchor_run_ignore() {
  local ns="$1" run ignore tmp
  ns_layout_rel_set run "$ns" run || return 0
  ns_layout_set ignore "$ns" gitignore || return 0
  [ ! -L "$ignore" ] || return 1
  [ -f "$ignore" ] && grep -qxF "$run/" "$ignore" || return 0
  tmp="$(mktemp "$ns/.gitignore.XXXXXX")" || return 1
  if cp -p "$ignore" "$tmp" \
    && awk -v old="$run/" -v new="/$run/" -f "$NS_STATE_LIB/state-receipt-anchor-run-ignore.awk" "$ignore" "$ignore" >"$tmp" \
    && mv "$tmp" "$ignore"; then
    return 0
  fi
  rm -f "$tmp"
  return 1
}

ns_receipt_write_session_state() {
  local file="$1" dir tmp
  dir="${file%/*}"
  [ ! -L "$dir" ] && [ ! -L "${dir%/*}" ] && [ ! -L "$file" ] || return 1
  mkdir -p "$dir" || return 1
  tmp="$(mktemp "$dir/.sessions.XXXXXX")" || return 1
  if printf '%s\n' "$2" >"$tmp" && mv "$tmp" "$file"; then return 0; fi
  rm -f "$tmp"
  return 1
}

ns_receipt_store_sessions() {
  local file
  file="$(ns_receipt_session_file "$1")" || return 0
  ns_receipt_ignore_sessions "$1" || return 1
  ns_receipt_write_session_state "$file" "$2"
}

# A journal written before the ledger update keeps the entire checkpoint recoverable.
ns_receipt_refresh() {
  local file label data
  file="$(ns_receipt_session_file "$1")" || return 0
  [ ! -L "$file.pending" ] || return 1
  [ -f "$file.pending" ] || return 0
  label="$(head -n1 "$file.pending")" || return 1
  data="$(ns_receipt_session_data "$1")" || return 1
  ns_receipt_store_sessions "$1" "$data" || return 1
  ns_receipt_redraw "$1" "$label" "$data" || return 1
  rm -f "$file.pending"
}

ns_receipt_forget_sessions() {
  local file
  file="$(ns_receipt_session_file "$1")" || return 0
  [ ! -L "${file%/*}" ] && [ ! -L "${file%/*/*}" ] || return 1
  rm -f "$file"
}

# ns_receipt_last_session <receipt> — the most recent session line, or nothing.
ns_receipt_last_session() { ns_receipt_session_data "$1" | tail -n1; }

# ns_receipt_progress_note <receipt> — the first line of the model's own text: the progress
# paragraph while the item runs. Cut to 160 characters.
ns_receipt_progress_note() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  ns_receipt_model_lines "$1" | awk '!/^#/ && NF { print substr($0, 1, 160); exit }'
}

# ns_iso_epoch <YYYY-MM-DDTHH:MMZ> — the UTC minute a duration line wrote, as epoch seconds.
ns_iso_epoch() {
  case "$1" in [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]Z) ;; *) return 1 ;; esac
  date -j -u -f '%Y-%m-%dT%H:%M:%SZ' "${1%Z}:00Z" +%s 2>/dev/null || date -u -d "${1%Z}:00" +%s 2>/dev/null
}

# ns_receipt_legacy_blocks <receipt> — the stacked usage blocks an older receipt carries, the ones
# that count, oldest first (receipt-legacy.awk).
ns_receipt_legacy_blocks() {
  local bin
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  bin="$(ns_usage_awk_bin)" || return 0
  "$bin" -f "$_NS_USAGE_AWK_DIR/receipt-legacy.awk" "$1"
}

# ns_receipt_legacy_sessions <receipt> — those blocks as session lines, so a receipt from before
# the Sessions table keeps every reading it was given when it is first rewritten.
ns_receipt_legacy_sessions() {
  local s e w p tok off hosts start end work paused in cw cr out rea extras
  while IFS=$'\t' read -r s e w p tok off hosts; do
    start="$(ns_iso_epoch "$s")" || start=-
    end="$(ns_iso_epoch "$e")" || end=-
    if [ "$off" = 1 ]; then
      work=off
      paused=off
    else
      work=-
      [ "$w" = - ] || work="$(ns_usage_parse_seconds "$w")"
      paused=0
      [ "$p" = - ] || paused="$(ns_usage_parse_seconds "$p")"
    fi
    if [ "$tok" = off ]; then
      in=off; cw=off; cr=off; out=off; rea=off
    elif [ "$tok" = - ]; then
      in=-; cw=-; cr=-; out=-; rea=-
    else
      read -r in cw cr out rea <<<"$tok"
    fi
    extras="cw=${cw:--} cr=${cr:--} rea=${rea:--} paused=$paused"
    [ -z "$hosts" ] || [ "$hosts" = - ] || extras="$extras host=$(printf '%s' "$hosts" | sed 's/; /+/g; s/ /\//g')"
    printf '%s %s %s %s %s %s %s %s\n' - "$start" "$end" "$work" "${in:--}" "${out:--}" ticked "$extras"
  done < <(ns_receipt_legacy_blocks "$1")
}

# ns_receipt_usage_section <session-lines> — the receipt's runtime section, drawn from every
# session the item was worked in: the Tokens and Time totals, one Sessions row per session with
# a total row, the handoffs between hosts, and the data the next redraw reads.
ns_receipt_usage_section() {
  local data="$1" line sid start end work in out ended rest n=0 word dim v key
  local cw cr rea paused why host effort pair commits note prev_host="" prev_end="" prev_commits="" prev_note=""
  local has_other=0 owner_guess="" run blank_zero=0
  # A helper or reviewer run is named from its coordinator. A tick the coordinator recorded as
  # zero, once one of those runs worked the item, reported no figure.
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    run="$(ns_session_extra "$line" run)"
    case "$run" in
      *-helper-*) has_other=1; owner_guess="${run%%-helper-*}" ;;
      *-review-*) has_other=1; owner_guess="${run%%-review-*}" ;;
    esac
  done <<EOF
$data
EOF
  local twork=0 tpause=0 twall=0 first="" last="" last_why="" hosts_seen="" handoffs="" rows="" rows_plain=""
  local row_lead row_end
  local budget="" budget_events="" t tkey tfields titems with shared_list="" own shared_union d
  local -a tot have off miss shared
  local i
  for i in 0 1 2 3 4; do tot[i]=0; have[i]=0; off[i]=0; miss[i]=0; shared[i]=0; done
  local havework=0 offwork=0 havepause=0 offpause=0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    read -r sid start end work in out ended rest <<<"$line"
    n=$((n + 1))
    cw="$(ns_session_extra "$line" cw)"
    cr="$(ns_session_extra "$line" cr)"
    rea="$(ns_session_extra "$line" rea)"
    paused="$(ns_session_extra "$line" paused)"
    why="$(ns_receipt_decode "$(ns_session_extra "$line" why)")"
    host="$(ns_session_extra "$line" host)"
    effort="$(ns_session_extra "$line" effort)"
    run="$(ns_session_extra "$line" run)"
    commits="$(ns_session_extra "$line" commits)"
    note="$(ns_receipt_decode "$(ns_session_extra "$line" note)")"
    v="$(ns_session_extra "$line" limit)"
    [ -z "$v" ] || budget="$(ns_receipt_decode "$v")"
    for v in soft hard; do
      key="$(ns_session_extra "$line" "$v")"
      [ -n "$key" ] || continue
      budget_events="$budget_events- $v limit reached $(ns_local_time "$key" || printf '—')"
      [ "$v" != hard ] || [ "$ended" != stopped ] || budget_events="$budget_events; closed as stopped"
      budget_events="$budget_events"$'\n'
    done
    i=0
    local cells=""
    own=""
    shared_union=""
    # A coordinator session that only closed the item, and wrote nothing but zeros, has no
    # figures. Adding those zeros would make the item look measured.
    blank_zero=0
    if [ "$has_other" -eq 1 ] && [ "$ended" = ticked ] && { [ -z "$run" ] || [ "$run" = "$owner_guess" ]; }; then
      blank_zero=1
      for v in "$in" "$out" "$cw" "$cr" "$rea"; do
        case "$v" in
          '' | -* | *[!0-9]* | 0) ;;
          *) blank_zero=0 ;;
        esac
      done
    fi
    if [ "$blank_zero" -eq 1 ]; then
      [ "$in" = 0 ] && in=-
      [ "$out" = 0 ] && out=-
      [ "$cw" = 0 ] && cw=-
      [ "$cr" = 0 ] && cr=-
      [ "$rea" = 0 ] && rea=-
    fi
    while IFS= read -r t; do
      [ -n "$t" ] || continue
      case "$t" in
        */*/*)
          tkey="${t%%/*}"; t="${t#*/}"; tfields="${t%%/*}"; titems="${t#*/}"
          ;;
        *)
          # A session recorded before turns were attributed carries the turn's reading and the items
          # that shared it, and no identity: it is one shared turn of its own.
          tkey="legacy:$t"; tfields="$t"
          with="$(ns_receipt_decode "$(ns_session_extra "$line" with)")"
          titems=";$(printf '%s\n' "${with//; /$'\n'}" | while IFS= read -r d; do
            [ -z "$d" ] || printf '%s;' "$(ns_usage_turn_enc "$d")"; done)"
          titems="${titems%;}"
          ;;
      esac
      case "$tkey:$titems" in
        legacy:* | *';'*)
          shared_union="$(ns_usage_add "$shared_union" "$tfields")"
          if ! printf '%s\n' "$shared_list" | cut -f1 | grep -qxF -- "$tkey"; then
            shared_list="$shared_list$tkey	$tfields	$titems"$'\n'
          fi
          ;;
        *) own="$(ns_usage_add "$own" "$tfields")" ;;
      esac
    done < <(ns_session_turns "$line")
    for v in "$in" "$out" "$cw" "$cr" "$rea"; do
      dim="$(_ns_session_dim "$i")"
      # A Cursor turn that covered only this item is its own reading.
      if [ "$v" != off ] && d="$(ns_usage_field "$own" "$dim")" && [ -n "$d" ]; then
        case "$v" in '' | *[!0-9]*) v="$d" ;; *) v=$((v + d)) ;; esac
      fi
      # One that covered several is shared: this item's part of it has no figure.
      if [ "$v" != off ] && d="$(ns_usage_field "$shared_union" "$dim")" && [ -n "$d" ]; then
        shared[i]=1
        case "$v" in
          '' | *[!0-9]* | 0) cells="$cells | not attributable" ;;
          *) tot[i]=$((tot[i] + v)); have[i]=1; cells="$cells | $(ns_usage_scale "$v") + not attributable" ;;
        esac
        i=$((i + 1))
        continue
      fi
      case "$v" in
        off) off[i]=1; cells="$cells | off" ;;
        '') miss[i]=1; cells="$cells | —" ;;
        *[!0-9]* | -) miss[i]=1; cells="$cells | unavailable" ;;
        *) tot[i]=$((tot[i] + v)); have[i]=1; cells="$cells | $(ns_usage_scale "$v")" ;;
      esac
      i=$((i + 1))
    done
    case "$work" in
      off) offwork=1; v=off ;;
      '' | *[!0-9]*) v=unavailable ;;
      *) twork=$((twork + work)); havework=1; v="$(ns_usage_duration "$work")" ;;
    esac
    local pcell
    case "$paused" in
      off) offpause=1; pcell=off ;;
      '') pcell='—' ;;
      *[!0-9]*) pcell=unavailable ;;
      0) havepause=1; pcell='—' ;;
      *) tpause=$((tpause + paused)); havepause=1; pcell="$(ns_usage_duration "$paused")"
        [ -z "$why" ] || last_why="$why" ;;
    esac
    case "$start" in '' | *[!0-9]*) ;; *)
      [ -n "$first" ] && [ "$first" -le "$start" ] || first="$start" ;;
    esac
    case "$end" in '' | *[!0-9]*) ;; *)
      [ -n "$last" ] && [ "$last" -ge "$end" ] || last="$end"
      case "$start" in '' | *[!0-9]*) ;; *) twall=$((twall + end - start)) ;; esac ;;
    esac
    pair="$host"$'\t'"$effort"
    if [ -n "$host" ] && ! printf '%s\n' "$hosts_seen" | grep -qxF -- "$pair"; then
      hosts_seen="$hosts_seen${hosts_seen:+$'\n'}$pair"
    fi
    [ "$sid" != - ] || sid='—'
    # One row two ways: with the token cells, and without them for a receipt that holds no figure.
    row_lead="$(printf '| %s | %s | %s | %s | %s | %s | %s' "$n" "$(printf '%s' "$sid" | cut -c1-8)" \
      "$(if [ -n "$host" ]; then ns_session_ran_words "$host" "$effort"; else printf '—'; fi)" \
      "$(ns_local_time "$start" || printf '—')" "$(ns_local_time "$end" || printf '—')" \
      "$v" "$pcell")"
    row_end=" | $(printf '%s' "$ended" | tr '-' ' ') |"
    rows="$rows$row_lead$cells$row_end"$'\n'
    rows_plain="$rows_plain$row_lead$row_end"$'\n'
    if [ -n "$prev_host" ] && [ -n "$host" ] && [ "$prev_host" != "$host" ]; then
      handoffs="$handoffs- $(ns_local_time "$prev_end" || printf '—') · $(ns_session_host_words "$prev_host") → $(ns_session_host_words "$host") · outgoing commits: $(printf '%s' "${prev_commits:-none}" | sed 's/,/, /g')"
      [ -z "$prev_note" ] || handoffs="$handoffs · last note: $prev_note"
      handoffs="$handoffs"$'\n'
    fi
    [ -z "$host" ] || prev_host="$host"
    prev_end="$end"
    prev_commits="$commits"
    prev_note="$note"
  done <<EOF
$data
EOF
  printf '<!-- usage -->\n'
  local no_figure=0
  if [ "${have[0]}${have[1]}${have[2]}${have[3]}${have[4]}" = 00000 ] && [ "${off[0]}" -eq 1 ]; then
    printf '**Tokens:** off\n'
  else
    local comment="" label j=0 hostline="" any_shared=0
    no_figure=0
    if [ "${have[0]}${have[1]}${have[2]}${have[3]}${have[4]}" = 00000 ]; then
      no_figure=1
      for j in 0 1 2 3 4; do
        [ "${shared[j]}" -eq 1 ] && any_shared=1
      done
      if [ "$any_shared" -eq 1 ]; then
        printf '**Tokens:** not attributable to this item\n'
      else
        printf '**Tokens:** unavailable\n'
      fi
    else
      printf '| Tokens | Amount |\n| --- | ---: |\n'
    fi
    for dim in input:0 cache_write:2 cache_read:3 output:1 reasoning:4; do
      j="${dim#*:}"
      label="$(ns_usage_dim_label "${dim%%:*}")"
      if [ "$no_figure" -eq 0 ]; then
        printf '| %s | %s |\n' "$label" \
          "$(_ns_session_shared "${shared[j]}" "${have[j]}" "$(_ns_session_total "${have[j]}" "${off[j]}" "$(ns_usage_scale "${tot[j]}")" "${miss[j]}")" "${tot[j]}")"
      fi
      if [ "${have[j]}" -eq 1 ]; then v="${tot[j]}"; else v=-; fi
      comment="$comment${comment:+ }$v"
    done
    # The pair is host/model<TAB>effort. This sentence names the host and the model; the
    # effort stays on the session row. Strip the tab before the first slash becomes a space.
    hostline="$(printf '%s\n' "$hosts_seen" | awk 'NF { sub(/\t.*/, ""); sub(/\//, " "); sub(/ -$/, ""); if ($0 != "") { printf "%s%s", s, $0; s = "; " } }')"
    word=sessions
    [ "$n" -ne 1 ] || word=session
    printf '\n<!-- tokens %s -->\n' "$comment"
    while IFS=$'\t' read -r tkey tfields titems; do
      # A legacy turn's reading is already inside another session's own figure.
      case "$tkey" in '' | legacy:*) continue ;; esac
      comment=""
      for dim in input cache_write cache_read output reasoning; do
        v="$(ns_usage_field "$tfields" "$dim")" || v=-
        comment="$comment${comment:+ }${v:--}"
      done
      printf '<!-- shared %s %s -->\n' "$(ns_usage_turn_enc "$tkey")" "$comment"
    done <<<"$shared_list"
    printf '%s · %s %s. %s\n' "${hostline:-unknown}" "$n" "$word" \
      "$(ns_usage_overlap "$(printf '%s' "${hostline:-unknown}" | cut -d' ' -f1)")"
  fi
  printf '\n'
  if [ "$havework" -eq 0 ] && [ "$offwork" -eq 1 ]; then
    printf '**Time:** off\n'
  else
    printf '| Time | |\n| --- | --- |\n| working | %s |\n' "$(ns_usage_duration "$twork")"
    if [ "$tpause" -gt 0 ]; then
      if [ -n "$last_why" ]; then
        printf '| paused | %s (%s) |\n' "$(ns_usage_duration "$tpause")" "$last_why"
      else
        printf '| paused | %s |\n' "$(ns_usage_duration "$tpause")"
      fi
    fi
    printf '| wall | %s |\n' "$(ns_usage_duration "$twall")"
    if [ -n "$first" ] && [ -n "$last" ]; then
      printf '| span | %s → %s |\n' "$(ns_local_time "$first")" "$(ns_local_time "$last")"
    fi
  fi
  word=sessions
  [ "$n" -ne 1 ] || word=session
  printf '\n**Sessions**\n\n'
  key="$(printf '%s\n' "$hosts_seen" | sed '/^$/d' | awk -f "$NS_STATE_LIB/state-session-ran-words.awk")"
  if [ "$no_figure" -eq 1 ]; then
    printf '| # | Shift | Host · model · effort | Start | End | Working | Paused | Ended |\n'
    printf '| --- | --- | --- | --- | --- | --- | --- | --- |\n'
    printf '%s' "$rows_plain"
  else
    printf '| # | Shift | Host · model · effort | Start | End | Working | Paused | Input | Output | Cache write | Cache read | Reasoning | Ended |\n'
    printf '| --- | --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |\n'
    printf '%s' "$rows"
  fi
  printf '| **Total** | %s %s | %s |  |  | **%s** | **%s**' "$n" "$word" "${key:-—}" \
    "$(_ns_session_total "$havework" "$offwork" "$(ns_usage_duration "$twork")")" \
    "$(if [ "$tpause" -gt 0 ]; then ns_usage_duration "$tpause"; elif [ "$havepause" -eq 1 ]; then printf '—'; elif [ "$offpause" -eq 1 ]; then printf off; else printf unavailable; fi)"
  if [ "$no_figure" -eq 0 ]; then
    for j in 0 1 2 3 4; do
      printf ' | **%s**' "$(_ns_session_shared "${shared[j]}" "${have[j]}" "$(_ns_session_total "${have[j]}" "${off[j]}" "$(ns_usage_scale "${tot[j]}")" "${miss[j]}")" "${tot[j]}")"
    done
  fi
  printf ' |  |\n'
  if [ -n "$shared_list" ]; then
    printf '\n**Shared turn**\n\nCursor reports usage once per agent turn. A turn that covers several items is one reading: it is shown on each of their receipts, not split between them, and counted once in the receipts index.\n\n'
    while IFS=$'\t' read -r tkey tfields titems; do
      [ -n "$tkey" ] || continue
      case "$tkey" in
        legacy:*)
          titems="$(_ns_turn_items_words "${titems#;}")"
          printf -- '- %s across this item%s, not split by item.\n' "$(ns_receipt_turn_words "$tfields")" \
            "${titems:+ and $titems}"
          ;;
        *) printf -- '- %s across items %s, not split by item.\n' "$(ns_receipt_turn_words "$tfields")" \
          "$(_ns_turn_items_words "$titems")" ;;
      esac
    done <<<"$shared_list"
  fi
  if [ -n "$handoffs" ]; then
    printf '\n**Handoffs**\n\n%s' "$handoffs"
  fi
  if [ -n "$budget_events" ]; then
    printf "\n**Budget** \`%s\`\n\n%s" "$budget" "$budget_events"
  fi
  printf '\n<!-- session-data\n%s\n-->\n<!-- /usage -->\n' "$data"
}

# ns_receipt_add_session <receipt> <label> <shift-id> <start> <end> <working-sec> <input> <output>
# <ended> [extras] — add one session to the item's receipt and redraw its runtime section. The
# section is drawn from the runtime ledger, so its totals stay exact across every shift
# the item was worked in, whatever happened to the live readings in between. `-` is an unknown
# shift or an unreported figure, and `off` a measurement the owner turned off; <ended> is ticked,
# switched-away, blocked or paused; [extras] are the named fields ns_gate_session_row records.
#
# The section sits under the heading, after the navigation line when the receipt has one, and is
# replaced in place, never stacked. A receipt written
# before it existed is folded in on its first redraw: its Sessions data is kept, and when it has
# none its stacked usage blocks become sessions (ns_receipt_legacy_sessions). A receipt that does
# not exist yet is created with its heading; one that does keeps its modification time.
ns_receipt_add_session() {
  local f="$1" label="$2" data row prior key file
  [ ! -L "$f" ] || return 0
  data="$(ns_receipt_session_data "$f")" || return 1
  [ -n "$data" ] || data="$(ns_receipt_legacy_sessions "$f")"
  row="$3 $4 $5 $6 $7 $8 $9"
  [ -z "${10:-}" ] || row="$row ${10}"
  # Which run worked the session: the shift's own, or a helper writing into its receipts.
  if [ -n "${NIGHTSHIFT_RUN-}" ] && [ -z "$(ns_session_extra "$row" run)" ]; then
    row="$row run=$NIGHTSHIFT_RUN"
  fi
  key="$(ns_session_extra "$row" checkpoint)"
  while IFS= read -r prior; do
    if [ "$prior" = "$row" ] || { [ -n "$key" ] && [ "$(ns_session_extra "$prior" checkpoint)" = "$key" ]; }; then
      ns_receipt_refresh "$f"
      return
    fi
  done <<<"$data"
  data="$(printf '%s\n%s' "$data" "$row" | sed '/^$/d')"
  ns_receipt_ignore_sessions "$f" || return 1
  file="$(ns_receipt_session_file "$f")" || file=""
  if [ -n "$file" ]; then ns_receipt_write_session_state "$file.pending" "$(printf '%s\n%s' "$label" "$data")" || return 1; fi
  ns_receipt_store_sessions "$f" "$data" || return 1
  ns_receipt_redraw "$f" "$label" "$data" || return 1
  [ -z "$file" ] || rm -f "$file.pending"
}

# ns_receipt_set_turns <receipt> <label> <checkpoint> <turns> — give the session that closed at
# <checkpoint> the Cursor turns that cover it, one ns_usage_turns_for value per line. Setting them
# again replaces them, so a turn read twice is never counted twice.
ns_receipt_set_turns() {
  local f="$1" label="$2" data new file
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  data="$(ns_receipt_session_data "$f")" || return 1
  [ -n "$data" ] || return 0
  new="$(printf '%s\n' "$data" | awk -v cp="checkpoint=$3" -v turns="$(printf '%s' "$4" | tr '\n' ' ')" -v model="${5:-}" -f "$NS_STATE_LIB/state-receipt-set-turns.awk")"
  [ "$new" != "$data" ] || return 0
  ns_receipt_ignore_sessions "$f" || return 1
  file="$(ns_receipt_session_file "$f")" || file=""
  if [ -n "$file" ]; then ns_receipt_write_session_state "$file.pending" "$(printf '%s\n%s' "$label" "$new")" || return 1; fi
  ns_receipt_store_sessions "$f" "$new" || return 1
  ns_receipt_redraw "$f" "$label" "$new" || return 1
  [ -z "$file" ] || rm -f "$file.pending"
}

ns_receipt_redraw() {
  local f="$1" label="$2" data="$3" block ref tmp fresh=0 rc=0
  [ ! -L "$f" ] || return 1
  mkdir -p "${f%/*}" 2>/dev/null || return 1
  if [ ! -f "$f" ]; then
    printf '# %s\n' "$label" >"$f" || return 1
    fresh=1
  fi
  block="$(mktemp "${TMPDIR:-/tmp}/ns-sessions.XXXXXX")" || return 1
  ns_receipt_usage_section "$data" >"$block" || { rm -f "$block"; return 1; }
  ref="$f.mtime.$$"
  [ "$fresh" -eq 1 ] || touch -r "$f" "$ref" 2>/dev/null || { rm -f "$block"; return 1; }
  tmp="$f.sessions.$$"
  if awk -v blockfile="$block" -f "$NS_STATE_LIB/state-receipt-redraw.awk" "$f" >"$tmp"; then
    mv "$tmp" "$f" || rc=1
  else
    rm -f "$tmp"
    rc=1
  fi
  rm -f "$block"
  if [ "$fresh" -eq 0 ]; then
    touch -r "$ref" "$f" 2>/dev/null || rc=1
    rm -f "$ref"
  fi
  return "$rc"
}

# ns_receipt_model_lines <file> — the lines the model wrote: everything outside the runtime
# section, the stacked usage blocks of older receipts, and the gate-written heading.
ns_receipt_model_lines() {
  local f="$1"
  { [ -f "$f" ] && [ ! -L "$f" ]; } || return 1
  awk -f "$NS_STATE_LIB/state-receipt-model-lines.awk" "$f"
}

# ns_receipt_has_model_text <file> — status 0 when a line exists outside the runtime section and
# the gate-written heading.
ns_receipt_has_model_text() {
  ns_receipt_model_lines "$1" 2>/dev/null | grep -q .
}

# ns_receipts_missing_nns <project> — one item number per ticked item with no model text.
ns_receipts_missing_nns() {
  local project="$1" punch ns receipts label id base nn
  ns="$project/.nightshift"
  ns_layout_set punch "$ns" punch-list
  ns_layout_set receipts "$ns" receipts
  [ -f "$punch" ] || return 0
  ns_receipts_enabled "$project" || return 0
  ns_item_rows "$punch" ticked | while IFS=$'\t' read -r label id || [ -n "$label" ]; do
    [ -n "$label" ] || continue
    base="$(ns_receipt_base "$project" "$label" "$id")"
    ns_receipt_has_model_text "$receipts/${base}.md" && continue
    nn="$(ns_receipt_nn "$label")"
    [ -n "$nn" ] || nn="$label"
    printf '%s\n' "$nn"
  done
}

ns_receipts_missing_count() {
  local n
  n="$(ns_receipts_missing_nns "$1" | grep -c . || true)"
  printf '%s' "${n:-0}"
}

# ns_usage_scale <n> — integer below 1000, then one decimal k, M, or B. Tenths are rounded half up
# on the exact integer, never through a binary fraction, so 1950 is 2.0k on every runtime; a value
# that rounds to 1000.0 of a unit reads as 1.0 of the next.
ns_usage_scale() {
  local n="$1"
  case "$n" in '' | *[!0-9]*) printf '%s' "$n"; return 0 ;; esac
  awk -v n="$n" -f "$NS_STATE_LIB/state-usage-scale.awk"
}

# ns_receipts_shift_date <project-dir> — Date: on the punch list, else the policy's createdAt
# in the local time zone of the host that runs the shift, else the local day the shift armed,
# else today.
ns_receipts_shift_date() {
  local punch policy day stamp epoch
  ns_layout_set punch "$1/.nightshift" punch-list
  ns_layout_set policy "$1/.nightshift" shift-policy
  if [ -f "$punch" ]; then
    day="$(sed -n 's/^Date:[[:space:]]*//p' "$punch" | head -n1)"
    day="${day%%[$'\r\n']*}"
    [ -n "$day" ] && { printf '%s' "$day"; return 0; }
  fi
  if [ -f "$policy" ]; then
    stamp="$(sed -n 's/.*"createdAt"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$policy" | head -n1)"
    if [ -n "$stamp" ]; then
      epoch="$(date -j -u -f '%Y-%m-%dT%H:%M:%SZ' "$stamp" +%s 2>/dev/null || date -u -d "$stamp" +%s 2>/dev/null)" || epoch=""
      case "$epoch" in
        '' | *[!0-9]*) ;;
        *)
          day="$(date -r "$epoch" +%Y-%m-%d 2>/dev/null || date -d "@$epoch" +%Y-%m-%d 2>/dev/null)" || day=""
          [ -n "$day" ] && { printf '%s' "$day"; return 0; }
          ;;
      esac
    fi
  fi
  # A filed policy leaves the moment the shift armed, the local day the policy would have named.
  day="$(awk -F '\t' '$2 == "arm" { print $1; exit }' "$(ns_usage_dir "$1/.nightshift")/marks.tsv" 2>/dev/null)"
  case "$day" in
    '' | *[!0-9]*) ;;
    *) date -r "$day" +%Y-%m-%d 2>/dev/null || date -d "@$day" +%Y-%m-%d 2>/dev/null && return 0 ;;
  esac
  date +%Y-%m-%d
}

# _ns_receipt_legacy_cells <counted-blocks> — ns_receipt_usage_cells for an older receipt's
# stacked blocks: the counted blocks summed, each measurement off only when every block says so.
_ns_receipt_legacy_cells() {
  local s e w p tok off hosts a b c d x in=0 cw=0 cr=0 out=0 rea=0 work=0 pause=0
  local tokens=0 tokoff=0 times=0 timeoff=0 usage='—' time='—'
  while IFS=$'\t' read -r s e w p tok off hosts; do
    if [ "$tok" = off ]; then
      tokoff=$((tokoff + 1))
    elif [ -n "$tok" ] && [ "$tok" != - ]; then
      read -r a b c d x <<<"$tok"
      in=$((in + ${a:-0})); cw=$((cw + ${b:-0})); cr=$((cr + ${c:-0}))
      out=$((out + ${d:-0})); rea=$((rea + ${x:-0}))
      tokens=$((tokens + 1))
    fi
    if [ "$off" = 1 ]; then
      timeoff=$((timeoff + 1))
    elif [ -n "$w" ] && [ "$w" != - ]; then
      work=$((work + $(ns_usage_parse_seconds "$w")))
      [ -z "$p" ] || [ "$p" = - ] || pause=$((pause + $(ns_usage_parse_seconds "$p")))
      times=$((times + 1))
    fi
  done <<EOF
$1
EOF
  if [ "$tokens" -gt 0 ]; then
    usage="input $(ns_usage_scale "$in") · cache_write $(ns_usage_scale "$cw") · cache_read $(ns_usage_scale "$cr") · output $(ns_usage_scale "$out") · reasoning $(ns_usage_scale "$rea")"
  elif [ "$tokoff" -gt 0 ]; then
    usage=off
  fi
  if [ "$times" -gt 0 ]; then
    time="$(ns_receipts_time_cell "$work" "$pause")"
  elif [ "$timeoff" -gt 0 ]; then
    time=off
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$in" "$cw" "$cr" "$out" "$rea" "$work" "$pause" "$usage" "$time" "$((in + out))" \
    "$(if [ "$tokens" -gt 0 ]; then printf 11111; else printf 00000; fi)"
}

# ns_receipt_usage_cells <file> — input, cache_write, cache_read, output, reasoning, work
# seconds, pause seconds, the named usage cell, and the time cell, tab separated. A receipt
# with no runtime block reads as zeros and dashes. An `x-<name>` sidecar is read when the
# item file itself has no exact line (the old tick-label bug).
#
# The runtime section is read when there is one: its totals already cover every session. An older
# receipt with several stacked usage blocks is read block by block (receipt-legacy.awk), summing
# the ones that are sessions of their own and skipping the ones a newer block already holds.
# _ns_receipt_exact_time <receipt> — `<working-seconds> <paused-seconds>` summed from the item's
# session records, the same figures the timeline's legend adds up. Nothing when no session carries
# a working figure, so the caller keeps what the receipt's text says.
_ns_receipt_exact_time() {
  ns_receipt_session_data "$1" 2>/dev/null | awk '
    $4 ~ /^[0-9]+$/ { work += $4; seen = 1
      for (i = 5; i <= NF; i++) if ($i ~ /^paused=[0-9]+$/) pause += substr($i, 8) }
    END { if (seen) printf "%d %d", work, pause }'
}

ns_receipt_usage_cells() {
  local f="$1" receipt="$1" exact_time dir base sidecar exact comment in=0 cw=0 cr=0 out=0 rea=0 tok_sum=0
  local usage='—' time='—' work=0 pause=0 raw work_s pause_s section="" legacy="" measured=00000 _
  dir="${f%/*}"
  base="${f##*/}"
  if [ -f "$f" ] && { grep -q 'exact:' "$f" 2>/dev/null || grep -q '<!-- tokens ' "$f" 2>/dev/null; }; then
    :
  else
    sidecar="$dir/x-${base}"
    [ -f "$sidecar" ] && f="$sidecar"
  fi
  if [ -f "$f" ] && grep -q '^<!-- usage -->' "$f" 2>/dev/null; then
    section="$(mktemp "${TMPDIR:-/tmp}/ns-cells.XXXXXX")" || section=""
    if [ -n "$section" ]; then
      awk '/^<!-- usage -->/ { on = 1; next } /^<!-- \/usage -->/ { on = 0 } on' "$f" >"$section"
      f="$section"
    fi
  elif [ -f "$f" ]; then
    legacy="$(ns_receipt_legacy_blocks "$f")"
  fi
  if [ "$(printf '%s\n' "$legacy" | grep -c .)" -gt 1 ]; then
    _ns_receipt_legacy_cells "$legacy"
    return 0
  fi
  if [ -f "$f" ]; then
    comment="$(sed -n 's/^<!--[[:space:]]*tokens[[:space:]]\{1,\}\(.*\)-->/\1/p' "$f" | head -n1)"
    comment="${comment%"${comment##*[![:space:]]}"}"
    if [ -n "$comment" ]; then
      read -r in cw cr out rea _ <<<"$comment"
      usage="$(_ns_receipt_usage_words "$in" "$cw" "$cr" "$out" "$rea" \
        "$(ns_receipt_shared_readings "$f" | awk -f "$NS_STATE_LIB/state-receipt-usage-cells.awk")")"
      measured="${usage##*$'\t'}"
      usage="${usage%$'\t'*}"
      case "$in" in '' | *[!0-9]*) in=0 ;; esac
      case "$cw" in '' | *[!0-9]*) cw=0 ;; esac
      case "$cr" in '' | *[!0-9]*) cr=0 ;; esac
      case "$out" in '' | *[!0-9]*) out=0 ;; esac
      case "$rea" in '' | *[!0-9]*) rea=0 ;; esac
      tok_sum=$((in + out))
    else
      exact="$(sed -n 's/.*exact:[[:space:]]*\([0-9][0-9]* \/ [0-9][0-9]* \/ [0-9][0-9]* \/ [0-9][0-9]* \/ [0-9][0-9]*\).*/\1/p' "$f" | head -n1)"
      if [ -n "$exact" ]; then
        in="${exact%% /*}"; exact="${exact#* / }"
        cw="${exact%% /*}"; exact="${exact#* / }"
        cr="${exact%% /*}"; exact="${exact#* / }"
        out="${exact%% /*}"; rea="${exact#* / }"
        tok_sum=$((in + out))
        measured=11111
        usage="input $(ns_usage_scale "$in") · cache_write $(ns_usage_scale "$cw") · cache_read $(ns_usage_scale "$cr") · output $(ns_usage_scale "$out") · reasoning $(ns_usage_scale "$rea")"
      fi
    fi
    work_s="$(sed -n 's/^| working |[[:space:]]*//p' "$f" | head -n1)"
    if [ -n "$work_s" ]; then
      work_s="${work_s%% |*}"
      work_s="${work_s%"${work_s##*[![:space:]]}"}"
      work="$(ns_usage_parse_seconds "$work_s")"
      pause_s="$(sed -n 's/^| paused |[[:space:]]*//p' "$f" | head -n1)"
      if [ -n "$pause_s" ]; then
        pause_s="${pause_s%% |*}"
        pause_s="${pause_s%%(*}"
        pause_s="${pause_s%"${pause_s##*[![:space:]]}"}"
        pause="$(ns_usage_parse_seconds "$pause_s")"
      fi
      time="$(ns_receipts_time_cell "$work" "$pause")"
    else
      raw="$(sed -n 's/^\*\*Duration:\*\*[[:space:]]*//p' "$f" | head -n1)"
      if [ -n "$raw" ]; then
        case "$raw" in
          *' working'*) work_s="${raw%% working*}" ;;
          *' ('*) work_s="${raw%% (*}" ;;
          *) work_s="$raw" ;;
        esac
        work_s="${work_s%"${work_s##*[![:space:]]}"}"
        work="$(ns_usage_parse_seconds "$work_s")"
        case "$raw" in
          *' paused '*)
            pause_s="${raw#* paused }"
            pause_s="${pause_s%%,*}"
            pause_s="${pause_s%%)*}"
            pause_s="${pause_s%"${pause_s##*[![:space:]]}"}"
            pause="$(ns_usage_parse_seconds "$pause_s")"
            ;;
        esac
        time="$(ns_receipts_time_cell "$work" "$pause")"
      fi
    fi
    if grep -qE '^\| (input|output) \| unavailable \|' "$f" && [ "$measured" = 11111 ]; then
      usage=unavailable
      measured=00000
    fi
    # The text rounds an hour or more to the minute; the totals add the exact seconds.
    if [ "$time" != '—' ]; then
      exact_time="$(_ns_receipt_exact_time "$receipt")"
      if [ -n "$exact_time" ]; then
        work="${exact_time%% *}"
        pause="${exact_time##* }"
        time="$(ns_receipts_time_cell "$work" "$pause")"
      fi
    fi
    # A measurement the owner turned off says so, rather than reading as one nobody reported.
    grep -qx '\*\*Tokens:\*\* off' "$f" 2>/dev/null && usage=off
    grep -qx '\*\*Time:\*\* off' "$f" 2>/dev/null && time=off
  fi
  [ -z "$section" ] || rm -f "$section"
  [ "$usage" != off ] || measured=00000
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$in" "$cw" "$cr" "$out" "$rea" "$work" "$pause" "$usage" "$time" "$tok_sum" "$measured"
}

# _ns_receipt_usage_words <in> <cw> <cr> <out> <rea> <shared-flags> — an index row's usage cell
# from a receipt's tokens marker, and which dimensions it measured, tab separated. A dimension
# nothing measured is unavailable, never zero; one a shared Cursor turn covers has no figure of its
# own for this item.
_ns_receipt_usage_words() {
  local flags="$6" out="" measured="" j=0 dim v s word
  for dim in input cache_write cache_read output reasoning; do
    j=$((j + 1))
    v="${!j}"
    s="${flags:$((j - 1)):1}"
    case "$v" in
      '' | *[!0-9]*)
        measured="${measured}0"
        if [ "$s" = 1 ]; then word='not attributable'; else word=unavailable; fi
        ;;
      *)
        measured="${measured}1"
        word="$(ns_usage_scale "$v")"
        [ "$s" != 1 ] || word="$word + not attributable"
        ;;
    esac
    out="$out${out:+ · }$dim $word"
  done
  [ "$measured" != 00000 ] || [ "$flags" != 00000 ] || out=unavailable
  printf '%s\t%s' "$out" "$measured"
}

# ns_receipt_shared_readings <file> — the shared Cursor turns a receipt's runtime section lists, one
# `<identity> <input> <cache-write> <cache-read> <output> <reasoning>` line each, `-` for a dimension
# the turn did not report.
ns_receipt_shared_readings() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  # A file holding only the section, as ns_receipt_usage_cells reads it, is read whole.
  awk -f "$NS_STATE_LIB/state-receipt-shared-readings.awk" "$1" "$1"
}

# ns_usage_parse_seconds <1h 25m|11m 35s|45s> — integer seconds, or 0.
ns_usage_parse_seconds() {
  local t="$1" h=0 m=0 s=0
  h="$(printf '%s' "$t" | grep -Eo '[0-9]+h' | head -n1 | tr -d h)"
  m="$(printf '%s' "$t" | grep -Eo '[0-9]+m' | head -n1 | tr -d m)"
  s="$(printf '%s' "$t" | grep -Eo '[0-9]+s' | head -n1 | tr -d s)"
  case "$h" in '' | *[!0-9]*) h=0 ;; esac
  case "$m" in '' | *[!0-9]*) m=0 ;; esac
  case "$s" in '' | *[!0-9]*) s=0 ;; esac
  printf '%s' "$((h * 3600 + m * 60 + s))"
}

# ns_receipts_morning_names <dir> — the shift summaries filed in <dir>, one name per line, byte order.
ns_receipts_morning_names() {
  local f name
  { [ -d "$1" ] && [ ! -L "$1" ]; } || return 0
  for f in "$1"/morning-*.md; do
    { [ -f "$f" ] && [ ! -L "$f" ]; } || continue
    name="${f##*/}"
    case "$name" in *.original.md) continue ;; esac
    printf '%s\n' "$name"
  done | LC_ALL=C sort
}

# ns_receipts_index_head <date> [dir] — the title, and a link to each shift summary in <dir>.
ns_receipts_index_head() {
  local name
  printf '# Receipts — %s\n\n' "$1"
  if [ -n "${2:-}" ]; then
    while IFS= read -r name; do
      [ -n "$name" ] || continue
      printf 'Shift summary: [%s](./%s)\n\n' "$name" "$name"
    done <<EOF
$(ns_receipts_morning_names "$2")
EOF
    if [ -f "$2/shift-map.md" ] && [ ! -L "$2/shift-map.md" ]; then
      printf 'Shift file map: [shift-map.md](./shift-map.md)\n\n'
    fi
  fi
}

# ns_tz_offset <epoch> — the machine's UTC offset at that moment, in seconds. Status 1 when the
# clock cannot say.
ns_tz_offset() {
  local z sign hh mm
  z="$(date -r "$1" +%z 2>/dev/null || date -d "@$1" +%z 2>/dev/null)" || return 1
  case "$z" in
    [+-][0-9][0-9][0-9][0-9]) ;;
    *) return 1 ;;
  esac
  sign=1
  case "$z" in
    -*) sign=-1 ;;
  esac
  z="${z#[+-]}"
  hh=$((10#${z%??}))
  mm=$((10#${z#??}))
  printf '%s' "$((sign * (hh * 3600 + mm * 60)))"
}

# ns_receipts_timeline_text <sessions> <svg> [shift-name] [date] — the image link, a unit separator,
# then the one summary line. Writes the chart to <svg>. Empty when no session has a span. The
# separator is not part of the page.
ns_receipts_timeline_text() {
  local sessions="$1" svg="$2" name="${3:-}" date="${4:-}"
  local rendered body summary tmp first tz
  [ -s "${sessions:-}" ] || { rm -f "$svg"; return 0; }
  first="$(awk -F "$(printf '\037')" '$2 ~ /^[0-9]+$/ { if (min == "" || $2 + 0 < min + 0) min = $2 } END { if (min != "") print min }' "$sessions")"
  tz=0
  if [ -n "$first" ]; then tz="$(ns_tz_offset "$first")" || tz=0; fi
  rendered="$(NS_TL_SHIFT="$name" NS_TL_DATE="$date" LC_ALL=C awk -v colours="$NS_STATE_LIB/model-colours.tsv" -v tzoff="$tz" -f "$NS_STATE_LIB/state-receipts-timeline.awk" "$sessions")" || rendered=""
  if [ -z "$rendered" ]; then rm -f "$svg"; return 0; fi
  body="$rendered"
  summary=""
  case "$rendered" in
    *$'\034'*)
      body="${rendered%%$'\034'*}"
      summary="${rendered#*$'\034'}"
      summary="${summary#$'\n'}"
      ;;
  esac
  if [ -z "$body" ]; then
    rm -f "$svg"
    printf '\034\n%s\n' "$summary"
    return 0
  fi
  tmp="$(mktemp "${svg}.XXXXXX")" || { printf '\034\n%s\n' "$summary"; return 0; }
  if printf '%s' "$body" >"$tmp" && mv -f "$tmp" "$svg"; then
    printf '![Timeline](./timeline.svg)\n\n\034\n%s\n' "$summary"
    return 0
  fi
  rm -f "$tmp"
  printf '\034\n%s\n' "$summary"
}

# _ns_index_fold_dim <current> <dimension> <fields> — a chart figure. off stays off. A blank or a
# dash takes the turn's reading; a number adds it.
_ns_index_fold_dim() {
  local cur="$1" d=""
  [ "$cur" != off ] || { printf '%s' "$cur"; return 0; }
  d="$(ns_usage_field "$3" "$2" 2>/dev/null)" || d=""
  [ -n "$d" ] || { printf '%s' "$cur"; return 0; }
  case "$cur" in
    '' | *[!0-9]*) printf '%s' "$d" ;;
    *) printf '%s' "$((cur + d))" ;;
  esac
}

# _ns_index_note_sessions <label> <owner> <receipt> <dest> — one interval per session, for the
# coordination total and the timeline. A run other than the owner is a helper or a reviewer.
# Fields after the role are the timeline's: how the session ended, its host, and its tokens.
# Cursor keeps a turn's reading on the session rather than in the positional figures. A turn
# that covered only this item belongs on its bar; one that covered several does not.
_ns_index_note_sessions() {
  local label="$1" owner="$2" receipt="$3" dest="$4"
  local line sid start end work inn outt ended run role host cw cr
  local turn tfields titems own
  [ -n "$receipt" ] || return 0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    read -r sid start end work inn outt ended _ <<<"$line"
    case "$start" in '' | *[!0-9]*) continue ;; esac
    case "$end" in '' | *[!0-9]*) continue ;; esac
    case "$work" in '' | *[!0-9]*) work=0 ;; esac
    run="$(ns_session_extra "$line" run)"
    host="$(ns_session_extra "$line" host)"
    cw="$(ns_session_extra "$line" cw)"
    cr="$(ns_session_extra "$line" cr)"
    own=""
    while IFS= read -r turn; do
      [ -n "$turn" ] || continue
      case "$turn" in
        */*/*)
          turn="${turn#*/}"
          tfields="${turn%%/*}"
          titems="${turn#*/}"
          ;;
        *) continue ;;
      esac
      case "$titems" in
        *';'*) continue ;;
      esac
      own="$(ns_usage_add "$own" "$tfields")"
    done < <(ns_session_turns "$line")
    if [ -n "$own" ]; then
      inn="$(_ns_index_fold_dim "$inn" input "$own")"
      cw="$(_ns_index_fold_dim "$cw" cache_write "$own")"
      cr="$(_ns_index_fold_dim "$cr" cache_read "$own")"
      outt="$(_ns_index_fold_dim "$outt" output "$own")"
    fi
    if [ -z "$run" ] || [ "$run" = "$owner" ]; then role=owner; else role=other; fi
    printf '%s\037%s\037%s\037%s\037%s\037%s\037%s\037%s\037%s\037%s\037%s\n' \
      "$label" "$start" "$end" "$work" "$role" "$ended" "$host" "$inn" "$cw" "$cr" "$outt" >>"$dest"
  done < <(ns_receipt_session_data "$receipt" 2>/dev/null || true)
}

# ns_receipts_index_rows <meta> <sessions> — the table rows. <meta> is one item per line, fields
# separated by the unit separator: label, state, worker, usage, work seconds, pause seconds, link,
# and the time cell (`off` when duration is off). Time the coordinator spent while a helper worked
# another item leaves this item and becomes one Coordination row under the items.
ns_receipts_index_rows() {
  local meta="$1" sessions="$2" coord label state worker usage work pause link time c total=0
  coord="$(mktemp "${TMPDIR:-/tmp}/ns-index-coord.XXXXXX")" || return 1
  if ! awk -f "$NS_STATE_LIB/state-receipt-coordination.awk" "$sessions" >"$coord"; then
    rm -f "$coord"
    return 1
  fi
  while IFS=$'\037' read -r label state worker usage work pause link time || [ -n "$label" ]; do
    [ -n "$label" ] || continue
    if [ "$time" != off ]; then
      c="$(awk -F "$(_ns_index_fs)" -v "l=$label" '$1 == l { print $2; exit }' "$coord")"
      case "$c" in '' | *[!0-9]*) c=0 ;; esac
      case "$work" in '' | *[!0-9]*) work=0 ;; esac
      case "$pause" in '' | *[!0-9]*) pause=0 ;; esac
      if [ "$c" -gt "$work" ]; then c="$work"; fi
      total=$((total + c))
      time="$(ns_receipts_time_cell "$((work - c))" "$pause")"
    fi
    printf '| %s | %s | %s | **%s** | **%s** | %s |\n' \
      "$label" "$state" "$worker" "$usage" "$time" "$link"
  done <"$meta"
  if [ "$total" -gt 0 ]; then
    printf '| Coordination |  |  | **—** | **%s** |  |\n' "$(ns_receipts_time_cell "$total" 0)"
  fi
  rm -f "$coord"
}

# The unit separator, as a one-character field separator awk can be given without a shell escape.
_ns_index_fs() { printf '\037'; }

# NS_DATABASE_FACTS — the file an item that changes a database fills in its receipt's folder.
# Nightshift draws the item's diagram and the shift's from these files; the model draws nothing.
NS_DATABASE_FACTS="database.md"

# _ns_receipt_item_label <receipt> — the item number its title starts with, or its file name.
_ns_receipt_item_label() {
  awk 'NR == 1 { sub(/\r$/, ""); sub(/^# /, ""); if (match($0, /^[0-9]+/)) print substr($0, 1, RLENGTH); else print FILENAME; exit }' "$1"
}

# _ns_receipt_has_database <receipt> — status 0 when the receipt has a Database changes section.
_ns_receipt_has_database() {
  awk '{ sub(/\r$/, "") } $0 == "## Database changes" { found = 1; exit } END { exit !found }' "$1"
}

# _ns_database_svg <rows> <svg> [net] — draws <svg> from <rows>; removes it when nothing is left to draw.
_ns_database_svg() {
  local rows="$1" svg="$2" net="${3:-0}" tmp
  tmp="$(mktemp "${svg}.XXXXXX")" || return 1
  if LC_ALL=C awk -v net="$net" -f "$NS_STATE_LIB/state-receipts-database.awk" "$rows" >"$tmp" && [ -s "$tmp" ]; then
    mv -f "$tmp" "$svg"
  else
    rm -f "$tmp" "$svg"
  fi
}

# ns_receipts_database_draw <receipts-dir> [nav] — draws each item's database.svg from the
# database.md in its receipt's folder, and the shift's receipts/database.svg from every item's file
# in list order. A shift with no database.md leaves the shift's diagram as it is.
ns_receipts_database_draw() {
  local dir="$1" nav="${2:-}" f base facts item rows all any=0
  [ -n "$nav" ] && [ -f "$nav" ] || return 0
  all="$(mktemp "${TMPDIR:-/tmp}/ns-database.XXXXXX")" || return 1
  while IFS= read -r f || [ -n "$f" ]; do
    { [ -f "$f" ] && [ ! -L "$f" ]; } || continue
    base="${f%.md}"
    facts="$base/$NS_DATABASE_FACTS"
    { [ -f "$facts" ] && [ ! -L "$facts" ]; } || continue
    any=1
    item="$(_ns_receipt_item_label "$f")"
    rows="$(mktemp "${TMPDIR:-/tmp}/ns-database-item.XXXXXX")" || continue
    LC_ALL=C awk -v item="$item" -f "$NS_STATE_LIB/state-receipts-database-rows.awk" "$facts" >"$rows" || :
    cat "$rows" >>"$all"
    _ns_database_svg "$rows" "$base/database.svg" 0 || :
    rm -f "$rows"
  done <"$nav"
  if [ "$any" -eq 1 ]; then _ns_database_svg "$all" "$dir/database.svg" 1 || :; fi
  rm -f "$all"
}

# ns_receipts_database_lines <receipts-dir> [nav] — the index's Database changes section: the
# shift's diagram, receipts/database.svg, when one exists, and each receipt in nav (one path a line,
# list order) that has a Database changes section, marked when its database.md is missing, since
# then nothing can draw its diagram. Nothing when neither exists.
ns_receipts_database_lines() {
  local dir="$1" nav="${2:-}" f title svg=0 listed="" mark
  ns_receipts_database_draw "$dir" "$nav" || :
  if [ -f "$dir/database.svg" ] && [ ! -L "$dir/database.svg" ]; then svg=1; fi
  if [ -n "$nav" ] && [ -f "$nav" ]; then
    while IFS= read -r f || [ -n "$f" ]; do
      { [ -f "$f" ] && [ ! -L "$f" ]; } || continue
      _ns_receipt_has_database "$f" || continue
      title="$(awk 'NR == 1 { sub(/\r$/, ""); sub(/^# /, ""); print; exit }' "$f")"
      mark=""
      [ -f "${f%.md}/$NS_DATABASE_FACTS" ] || mark=" — no \`$NS_DATABASE_FACTS\`, so no diagram"
      listed="$listed- [$title](./${f##*/})$mark"$'\n'
    done <"$nav"
  fi
  [ "$svg" -eq 1 ] || [ -n "$listed" ] || return 0
  printf '\n## Database changes\n\n'
  [ "$svg" -eq 0 ] || printf '![Database changes](./database.svg)\n\n'
  printf '%s' "$listed"
}

# ns_receipts_index_page <date> <dir> <meta> <sessions> <usage-total> <time-total> [shift-name] [nav] —
# the index page. The chart, then the table, then the one summary line.
ns_receipts_index_page() {
  local rendered chart summary
  ns_receipts_index_head "$1" "$2"
  rendered="$(ns_receipts_timeline_text "$4" "$2/timeline.svg" "${7:-}" "$1")" || rendered=""
  chart="$rendered"
  summary=""
  case "$rendered" in
    *$'\034'*)
      chart="${rendered%%$'\034'*}"
      summary="${rendered#*$'\034'}"
      summary="${summary#$'\n'}"
      ;;
  esac
  if [ -n "$chart" ]; then printf '%s' "$chart"; fi
  printf '| Item | State | Worker | **Usage** | **Time** | Receipt |\n'
  printf '| --- | --- | --- | --- | --- | --- |\n'
  ns_receipts_index_rows "$3" "$4" || return 1
  ns_receipts_index_totals "$5" "$6"
  if [ -n "$summary" ]; then printf '\n%s\n' "$summary"; fi
  ns_receipts_database_lines "$2" "${8:-}"
}

# ns_receipts_owner_run <receipts-dir> — the run whose receipts a folder holds, live under
# runs/<run>/receipts or filed the same way; empty for a workspace that keeps one shift.
ns_receipts_owner_run() {
  local up
  case "$1" in
    */runs/*/receipts)
      up="${1%/receipts}"
      printf '%s' "${up##*/}"
      ;;
  esac
}

# ns_receipt_span_facts <receipt> <owner-run> — what an item's sessions say about when and by whom
# it was worked: first start, last end, models and workers, separated by the unit separator.
ns_receipt_span_facts() {
  ns_receipt_session_data "$1" | awk -v owner="$2" -f "$NS_STATE_LIB/state-receipt-span-facts.awk"
}

# _ns_index_workers <facts> — an index row's Worker cell: who worked the item, with the model
# beside it when one was recorded and is not already the host name in that cell. — when nobody has.
_ns_index_workers() {
  local _a _b models workers
  IFS=$'\037' read -r _a _b models workers <<<"$1"
  if [ -z "$workers" ]; then
    printf '%s' '—'
    return
  fi
  if [ -n "$models" ] && ! printf '%s' "$workers" | grep -qF -- "$models"; then
    printf '%s · %s' "$workers" "$models"
  else
    printf '%s' "$workers"
  fi
}

# _ns_index_total <cell> <any-off> — a totals cell: off when nothing was measured because a row's
# measurement was turned off, the cell as it stands otherwise.
_ns_index_total() {
  if [ "$1" = '—' ] && [ "$2" -eq 1 ]; then printf 'off'; else printf '%s' "$1"; fi
}

# ns_receipts_index_totals <usage-cell> <time-cell> — the closing totals row of an index page.
ns_receipts_index_totals() {
  printf '| **Totals** |  |  | **%s** | **%s** |  |\n' "${1:-—}" "${2:-—}"
}

# _ns_flags_or <flags> <flags> — two measured-dimension strings, `1` wherever either has one.
_ns_flags_or() {
  local a="$1" b="$2" out="" j
  for j in 0 1 2 3 4; do
    if [ "${a:$j:1}" = 1 ] || [ "${b:$j:1}" = 1 ]; then out="${out}1"; else out="${out}0"; fi
  done
  printf '%s' "$out"
}

# _ns_index_usage_total <in> <cw> <cr> <out> <rea> <measured> <any-usage> <shared-readings> — the
# totals cell of an index page: every item's own reading, and each shared Cursor turn once however
# many items it covered. A dimension nothing measured is unavailable, never zero.
_ns_index_usage_total() {
  local -a tot=("$1" "$2" "$3" "$4" "$5")
  local measured="$6" key a j v out=""
  while read -r key a; do
    [ -n "$key" ] || continue
    j=0
    for v in $a; do
      case "$v" in
        '' | *[!0-9]*) ;;
        *) tot[j]=$((tot[j] + v)); measured="${measured:0:$j}1${measured:$((j + 1))}" ;;
      esac
      j=$((j + 1))
    done
  done < <(printf '%s\n' "$8" | awk 'NF && !seen[$1]++')
  if [ "$7" -eq 0 ] && [ "$measured" = 00000 ]; then
    printf '%s' '—'
    return 0
  fi
  if [ "$measured" = 00000 ]; then
    printf 'unavailable'
    return 0
  fi
  j=0
  for key in input cache_write cache_read output reasoning; do
    if [ "${measured:$j:1}" = 1 ]; then v="$(ns_usage_scale "${tot[j]}")"; else v=unavailable; fi
    out="$out${out:+ · }$key $v"
    j=$((j + 1))
  done
  printf '%s' "$out"
}

ns_receipts_time_cell() {
  local work="${1:-0}" pause="${2:-0}"
  case "$work" in '' | *[!0-9]*) work=0 ;; esac
  case "$pause" in '' | *[!0-9]*) pause=0 ;; esac
  if [ "$work" -eq 0 ] && [ "$pause" -eq 0 ]; then
    printf '%s' '—'
    return 0
  fi
  if [ "$pause" -gt 0 ]; then
    printf '%s working · %s paused' "$(ns_usage_duration "$work")" "$(ns_usage_duration "$pause")"
    return 0
  fi
  printf '%s working' "$(ns_usage_duration "$work")"
}

ns_receipts_time_total_cell() {
  ns_receipts_time_cell "${1:-0}" "${2:-0}"
}

# ns_receipts_item_names <project-dir> <open|ticked> — receipt file names for boxes in that state.
# A ticked item's receipt leaves live storage once the shift has ended; an open item's stays, so
# the next shift writes into the same file. A stopped item is not done, so it counts as open here.
ns_receipts_item_names() {
  local punch state="${2:-open}" label id
  ns_layout_set punch "$1/.nightshift" punch-list
  [ -f "$punch" ] || return 0
  [ "$state" = ticked ] || state=open
  { ns_item_rows "$punch" "$state"; [ "$state" = ticked ] || ns_item_rows "$punch" stopped; } | while IFS=$'\t' read -r label id || [ -n "$label" ]; do
    [ -n "$label" ] || continue
    printf '%s.md\n' "$(ns_receipt_base "$1" "$label" "$id")"
  done
}

ns_receipts_open_names() { ns_receipts_item_names "$1" open; }
ns_receipts_ticked_names() { ns_receipts_item_names "$1" ticked; }

# ns_receipts_item_order — receipt paths on stdin, printed in item order: numbered items by value
# (1, 2, 10), then letter-and-number ids by letters and value (A1, A2, A10, B1), then the rest by
# name. Keys are tab-separated and compared bytewise, so tab ends a shorter field first.
ns_receipts_item_order() {
  LC_ALL=C awk -f "$NS_STATE_ORDER_KEY_AWK" -f "$NS_STATE_LIB/state-receipts-item-order.awk" | LC_ALL=C sort | cut -f5-
}

# ns_receipts_heading_order — `<heading>\t<path>` lines on stdin, printed in the item order of the
# headings. A receipt named for its item's id sorts by the number and title its heading shows.
ns_receipts_heading_order() {
  LC_ALL=C awk -F'\t' -f "$NS_STATE_ORDER_KEY_AWK" -f "$NS_STATE_LIB/state-receipts-heading-order.awk" | LC_ALL=C sort | cut -f5-
}

# _ns_archive_receipt_headings <dir> — `<heading>\t<path>` for each item receipt filed in <dir>.
_ns_archive_receipt_headings() {
  local f label
  find "$1" -maxdepth 1 -type f -name '*.md' 2>/dev/null | while IFS= read -r f; do
    { [ -f "$f" ] && [ ! -L "$f" ]; } || continue
    case "${f##*/}" in
      README.md | morning-* | x-* | *.original.md | shift-map.md | architecture.md) continue ;;
    esac
    label="$(sed -n 's/^# //p' "$f" | head -n1)"
    label="${label%$'\r'}"
    [ -z "$label" ] || printf '%s\t%s\n' "$label" "$f"
  done
}

# ns_receipt_nav_line <previous> <next> <morning> — the one navigation line: the index, the
# previous receipt, the next receipt, and the morning page. An empty neighbour is left out.
ns_receipt_nav_line() {
  local line='[Index](./README.md)' sep=' · '
  [ -z "$1" ] || line="$line${sep}[← previous item](./$1)"
  [ -z "$2" ] || line="$line${sep}[next item →](./$2)"
  [ -z "$3" ] || line="$line${sep}[Morning page](./$3)"
  printf '%s' "$line"
}

# ns_receipt_set_nav <file> <line> — put <line> under the heading, between the navigation
# markers. A receipt with no heading is left as it is. The file is rewritten only when the
# text changed, and it keeps its modification time.
ns_receipt_set_nav() {
  local f="$1" tmp ref
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  tmp="$(mktemp "${TMPDIR:-/tmp}/ns-receipt-nav.XXXXXX")" || return 1
  if ! NS_RECEIPT_NAV="$2" awk -f "$NS_STATE_LIB/state-receipt-nav.awk" "$f" >"$tmp"; then
    rm -f "$tmp"
    return 1
  fi
  if cmp -s "$f" "$tmp"; then
    rm -f "$tmp"
    return 0
  fi
  ref="$f.mtime.$$"
  if ! touch -r "$f" "$ref" 2>/dev/null; then
    rm -f "$tmp"
    return 1
  fi
  if ! mv -f "$tmp" "$f"; then
    rm -f "$tmp" "$ref"
    return 1
  fi
  touch -r "$ref" "$f" 2>/dev/null || { rm -f "$ref"; return 1; }
  rm -f "$ref"
  return 0
}

# ns_receipts_stamp_nav <dir> <paths> — one navigation line under each receipt's heading.
# <paths> is the index order, one path per line. A receipt that does not exist yet is left out
# of the chain, so a link names a file beside it. A missing end or morning page is left off
# the line.
ns_receipts_stamp_nav() {
  local dir="$1" list="$2" morning="" i=0 n prev next f
  local -a have=()
  [ -f "$dir/README.md" ] && [ ! -L "$dir/README.md" ] || return 0
  morning="$(ns_receipts_morning_names "$dir" | tail -n 1)"
  while IFS= read -r f || [ -n "$f" ]; do
    [ -n "$f" ] || continue
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    have[${#have[@]}]="$f"
  done <"$list"
  n=${#have[@]}
  while [ "$i" -lt "$n" ]; do
    f="${have[$i]}"
    prev=""
    next=""
    [ "$i" -eq 0 ] || prev="${have[$((i - 1))]##*/}"
    [ "$i" -eq $((n - 1)) ] || next="${have[$((i + 1))]##*/}"
    ns_receipt_set_nav "$f" "$(ns_receipt_nav_line "$prev" "$next" "$morning")" || return 1
    i=$((i + 1))
  done
}

# ns_receipts_write_archive_index <dir> <date> [<open-names>] — the index of the item receipts
# filed in <dir>, written only when at least one landed there. A receipt named in the
# newline-separated <open-names> belongs to an item still open and is listed as open. Links stay
# siblings, because the receipts it lists are in that directory too. Each receipt then links to
# that index, the receipts beside it, and the morning page.
ns_receipts_write_archive_index() {
  local dir="$1" date_s="$2" open="${3:-}" index rows sessions nav f base label cells state facts owner rc=0
  local in cw cr out rea work pause usage time _sum measured
  local tin=0 tcw=0 tcr=0 tout=0 trea=0 twork=0 tpause=0 offu=0 offt=0 tmeasured=00000 anyu=0 turns=""
  { [ -d "$dir" ] && [ ! -L "$dir" ]; } || return 0
  index="$dir/README.md"
  [ -L "$index" ] && return 0
  rows="$(mktemp "${TMPDIR:-/tmp}/ns-archive-index.XXXXXX")" || return 0
  sessions="$(mktemp "${TMPDIR:-/tmp}/ns-archive-sessions.XXXXXX")" || { rm -f "$rows"; return 0; }
  nav="$(mktemp "${TMPDIR:-/tmp}/ns-archive-nav.XXXXXX")" || { rm -f "$rows" "$sessions"; return 0; }
  : >"$rows"
  : >"$sessions"
  : >"$nav"
  owner="$(ns_receipts_owner_run "$dir")"
  while IFS=$'\t' read -r label f; do
    [ -n "$f" ] || continue
    base="${f##*/}"
    cells="$(ns_receipt_usage_cells "$f")"
    IFS=$'\t' read -r in cw cr out rea work pause usage time _sum measured <<EOF
$cells
EOF
    tin=$((tin + in)); tcw=$((tcw + cw)); tcr=$((tcr + cr))
    tout=$((tout + out)); trea=$((trea + rea)); twork=$((twork + work)); tpause=$((tpause + pause))
    tmeasured="$(_ns_flags_or "$tmeasured" "${measured:-00000}")"
    case "$usage" in off) offu=1 ;; '—') ;; *) anyu=1 ;; esac
    turns="$turns$(ns_receipt_shared_readings "$f")"$'\n'
    [ "$time" != off ] || offt=1
    case $'\n'"$open"$'\n' in
      *$'\n'"$base"$'\n'*) state=open ;;
      *) state=ticked ;;
    esac
    facts="$(ns_receipt_span_facts "$f" "$owner")"
    _ns_index_note_sessions "$label" "$owner" "$f" "$sessions"
    printf '%s\037%s\037%s\037%s\037%s\037%s\037%s\037%s\n' \
      "$label" "$state" "$(_ns_index_workers "$facts")" "$usage" "$work" "$pause" \
      "$(ns_receipt_cell "$dir" "$base")" "$time" >>"$rows"
    printf '%s\n' "$f" >>"$nav"
  done <<FIND
$(_ns_archive_receipt_headings "$dir" | ns_receipts_heading_order)
FIND
  if [ ! -s "$rows" ]; then
    rm -f "$rows" "$sessions" "$nav" "$dir/timeline.svg"
    return 0
  fi
  ns_receipts_index_page "$date_s" "$dir" "$rows" "$sessions" \
    "$(_ns_index_total "$(_ns_index_usage_total "$tin" "$tcw" "$tcr" "$tout" "$trea" "$tmeasured" "$anyu" "$turns")" "$offu")" \
    "$(_ns_index_total "$(ns_receipts_time_total_cell "$twork" "$tpause")" "$offt")" "" "$nav" >"$index" 2>/dev/null || :
  if [ -f "$index" ] && [ ! -L "$index" ]; then
    ns_receipts_stamp_nav "$dir" "$nav" || rc=1
  fi
  rm -f "$rows" "$sessions" "$nav"
  return "$rc"
}

# ns_receipts_write_index <project-dir> [remaining] — rewrite receipts/README.md from the list,
# marks, files. `remaining` writes the index a live receipts folder still needs — every open item
# and every ticked item whose receipt is still there — and removes it when nothing is left. Each
# receipt then links to that index, the receipts beside it, and the morning page. The run's
# overview page is rewritten from the same records.
ns_receipts_write_index() {
  local project="$1" mode="${2:-}" punch
  local dir index date_s state base cells
  local in cw cr out rea work pause usage time _sum measured
  local tin=0 tcw=0 tcr=0 tout=0 trea=0 twork=0 tpause=0 offu=0 offt=0 tmeasured=00000 anyu=0 turns=""
  local label id items rows sessions nav armed facts owner read_failed=0 rc=0 shift_name
  ns_layout_set punch "$project/.nightshift" punch-list
  dir="$(ns_receipts_dir "$project")"
  [ -n "$dir" ] || return 0
  if [ "$mode" = remaining ]; then
    [ -d "$dir" ] || return 0
  else
    mkdir -p "$dir" 2>/dev/null || return 0
  fi
  [ ! -L "$dir" ] || return 0
  ns_layout_set index "$project/.nightshift" receipts-index
  [ -L "$index" ] && return 0
  # Between shifts a receipt moves to the name its item carries now; while one is armed the names
  # hold still, so the model keeps writing the file it was given.
  ns_layout_set armed "$project/.nightshift" armed
  { [ -e "$armed" ] || [ -L "$armed" ]; } || ns_receipts_rename "$project"
  date_s="$(ns_receipts_shift_date "$project")"
  items="$(mktemp "${TMPDIR:-/tmp}/ns-receipts-index.XXXXXX")" || return 0
  rows="$(mktemp "${TMPDIR:-/tmp}/ns-receipts-rows.XXXXXX")" || { rm -f "$items"; return 0; }
  sessions="$(mktemp "${TMPDIR:-/tmp}/ns-receipts-sessions.XXXXXX")" || { rm -f "$items" "$rows"; return 0; }
  nav="$(mktemp "${TMPDIR:-/tmp}/ns-receipts-nav.XXXXXX")" || { rm -f "$items" "$rows" "$sessions"; return 0; }
  : >"$sessions"
  : >"$nav"
  owner="$(ns_receipts_owner_run "$dir")"
  : >"$items"
  if [ -f "$punch" ]; then
    ns_item_states "$punch" >"$items" || :
  fi
  : >"$rows"
  while IFS=$'\t' read -r state label id || [ -n "$state" ]; do
    [ -n "$label" ] || continue
    base="$(ns_receipt_base "$project" "$label" "$id")"
    if [ "$mode" = remaining ] && [ "$state" = ticked ] && [ ! -f "$dir/${base}.md" ]; then
      continue
    fi
    if ! ns_receipt_refresh "$dir/${base}.md" || ! cells="$(ns_receipt_usage_cells "$dir/${base}.md")"; then
      read_failed=1
      break
    fi
    IFS=$'\t' read -r in cw cr out rea work pause usage time _sum measured <<EOF
$cells
EOF
    tin=$((tin + in)); tcw=$((tcw + cw)); tcr=$((tcr + cr))
    tout=$((tout + out)); trea=$((trea + rea)); twork=$((twork + work)); tpause=$((tpause + pause))
    tmeasured="$(_ns_flags_or "$tmeasured" "${measured:-00000}")"
    case "$usage" in off) offu=1 ;; '—') ;; *) anyu=1 ;; esac
    turns="$turns$(ns_receipt_shared_readings "$dir/${base}.md")"$'\n'
    [ "$time" != off ] || offt=1
    facts="$(ns_receipt_span_facts "$dir/${base}.md" "$owner")"
    _ns_index_note_sessions "$label" "$owner" "$dir/${base}.md" "$sessions"
    printf '%s\037%s\037%s\037%s\037%s\037%s\037%s\037%s\n' \
      "$label" "$state" "$(_ns_index_workers "$facts")" "$usage" "$work" "$pause" \
      "$(ns_receipt_cell "$dir" "${base}.md")" "$time" >>"$rows"
    printf '%s\n' "$dir/${base}.md" >>"$nav"
  done <"$items"
  if [ "$read_failed" -eq 1 ]; then rm -f "$items" "$rows" "$sessions" "$nav"; return 1; fi
  if [ "$mode" = remaining ] && [ ! -s "$rows" ]; then
    rm -f "$index" "$dir/timeline.svg" "$items" "$rows" "$sessions" "$nav"
    ns_run_page_write "$project/.nightshift" || true
    return 0
  fi
  # Written aside and moved into place: a coordinator and its helpers rewrite this one index, and a
  # reader never sees half of it.
  shift_name="$(ns_shift_name "$punch" 2>/dev/null || true)"
  if ! ns_receipts_index_page "$date_s" "$dir" "$rows" "$sessions" \
    "$(_ns_index_total "$(_ns_index_usage_total "$tin" "$tcw" "$tcr" "$tout" "$trea" "$tmeasured" "$anyu" "$turns")" "$offu")" \
    "$(_ns_index_total "$(ns_receipts_time_total_cell "$twork" "$tpause")" "$offt")" "$shift_name" "$nav" >"$index.$$" 2>/dev/null \
    || ! mv -f "$index.$$" "$index" 2>/dev/null; then
    rm -f "$index.$$"
  fi
  if [ -f "$index" ] && [ ! -L "$index" ]; then
    ns_receipts_stamp_nav "$dir" "$nav" || rc=1
  fi
  rm -f "$items" "$rows" "$sessions" "$nav"
  ns_run_page_write "$project/.nightshift" || true
  return "$rc"
}

# ns_archive <project-dir> <field> — one field of the archive block, or empty.
ns_archive() {
  ns_policy_pref "$1" archive "$2"
}

# The ending marker carries what filing still needs after the live policy has moved.
#
# Clock-out archives the policy, and a later Archive would then have no shift id to name a
# directory after and no frozen archive settings to file into — so one shift's records could land
# half under its own name and half under a date, and an owner edit between the two would move the
# destination. The marker that already says the shift ended says which shift, and where it files.
# One line per field, `key=value`, and an empty marker stays a valid ending.
#
# ns_ended_record <state-dir> <shift-id> <archive-root-name> <archive-layout> [<shift-name>
# <archive-folder> [<host>]] — the folder is the one clock-out claimed for the shift, by its name
# under the archive root, so every later filing of that shift returns to it whatever day it runs.
# The host is the one that worked the shift, kept for the morning page once the session record is
# gone. endedAt is the epoch of this write, the moment the shift ended. The morning page reads it
# instead of the file's modification time, which a later write to the marker would move.
ns_ended_record() {
  local ns="$1" ended at=""
  [ -d "$ns" ] || return 0
  ns_layout_set ended "$ns" ended
  [ -L "$ended" ] && rm -f "$ended"
  at="$(date +%s 2>/dev/null)" || at=""
  case "$at" in '' | *[!0-9]*) at="" ;; esac
  printf 'shiftId=%s\narchiveRoot=%s\narchiveLayout=%s\nshiftName=%s\narchiveFolder=%s\nhost=%s\nendedAt=%s\n' \
    "$2" "$3" "$4" "${5-}" "${6-}" "${7-}" "$at" >"$ended" 2>/dev/null || :
}

# ns_shift_name <punch-list> — the name the owner gave the shift on the list's title line, as in
# `# Punch List — Archive follow-ups`, with an em or en dash, a hyphen or a colon after the words.
# The title is the first line after any opening note: blank lines, `>` quote lines and HTML
# comment blocks before it are passed over. Nothing when the title carries no name.
ns_shift_name() {
  local line="" re in_comment=0
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  re=$'^#[[:space:]]+Punch[[:space:]]+List[[:space:]]*(\xe2\x80\x94|\xe2\x80\x93|-|:)[[:space:]]*(.*[^[:space:]])[[:space:]]*$'
  while IFS= read -r line || [ -n "$line" ]; do
    line="${line%$'\r'}"
    if [ "$in_comment" = 1 ]; then
      [[ $line == *'-->'* ]] && in_comment=0
      continue
    fi
    [[ $line =~ ^[[:space:]]*$ ]] && continue
    [[ $line =~ ^[[:space:]]*\> ]] && continue
    if [[ $line =~ ^[[:space:]]*\<!-- ]]; then
      [[ $line == *'-->'* ]] || in_comment=1
      continue
    fi
    [[ $line =~ $re ]] && printf '%s' "${BASH_REMATCH[2]}"
    return 0
  done <"$1"
}

# ns_ended_field <project-dir> <key> — one field of the ending marker, or empty.
ns_ended_field() {
  local f
  ns_layout_set f "$1/.nightshift" ended
  [ -f "$f" ] && [ ! -L "$f" ] || return 0
  sed -n "s/^$2=//p" "$f" 2>/dev/null | head -n1
}

# ns_state_path <state-dir> <relative-name> — a nested path under the Nightshift state area, or
# status 2. The whole chain is checked, not just its last component: a link anywhere along it is
# what an escape actually looks like, because `linked/history` reaches outside while `history` is
# an ordinary directory nobody would question.
#
# Refused: an absolute or ~ path, any component that is empty, `.`, `..` or begins with a dot,
# an existing component that is a symlink, an existing component that is not a directory, and the
# state directory itself. Then the deepest ancestor that exists is canonicalised and checked to
# be the state directory or inside it — comparing the real paths rather than trusting that the
# text of one is a prefix of the other.
ns_state_path() {
  local ns="$1" rel="$2" path comp rest deepest canon_ns canon_deep
  case "$rel" in
    '' | . | /* | '~'*) return 2 ;;
  esac
  path="$ns"
  deepest="$ns"
  rest="$rel"
  while [ -n "$rest" ]; do
    comp="${rest%%/*}"
    case "$rest" in */*) rest="${rest#*/}" ;; *) rest="" ;; esac
    case "$comp" in
      '' | .*) return 2 ;;
    esac
    path="$path/$comp"
    [ ! -L "$path" ] || return 2
    if [ -e "$path" ]; then
      [ -d "$path" ] || return 2
      deepest="$path"
    fi
  done
  canon_ns="$(cd -P "$ns" 2>/dev/null && pwd -P)" || return 2
  canon_deep="$(cd -P "$deepest" 2>/dev/null && pwd -P)" || return 2
  case "$canon_deep" in
    "$canon_ns" | "$canon_ns"/*) ;;
    *) return 2 ;;
  esac
  printf '%s' "$path"
}

# ns_archive_root <project-dir> — the directory dated archives live in, as an absolute path.
# The name is the owner's; where it may sit is not. It stays inside the Nightshift state area,
# and a request to leave it is refused with status 2 so the caller says so rather than writing
# the owner's records somewhere they cannot find them. Writing outside the state area is an
# unsupported request, not a setting.
ns_archive_root() {
  local ns="$1/.nightshift" name key live
  name="$(ns_archive "$1" root)"
  [ -n "$name" ] || ns_layout_rel_set name "$ns" archive
  # The live records are not an archive destination: filing into them would file a shift on top
  # of the shift that is still running.
  for key in receipts inbox staging product run; do
    ns_layout_rel_set live "$ns" "$key" || continue
    case "$name" in
      "$live" | "$live"/*) return 2 ;;
    esac
  done
  ns_state_path "$ns" "$name" || return 2
}

# ns_archive_dest <path> — status 0 when one file may be written at that exact path. A directory
# containment check says nothing about the leaf: a link left where a receipt is about to land
# would still carry its bytes somewhere else.
ns_archive_dest() {
  [ ! -L "$1" ] || return 2
  [ ! -e "$1" ] || [ -f "$1" ] || return 2
}

# ns_archive_dir <project-dir> <date> <shift-id> [<shift-name>] — the directory one shift is filed
# into.
#
# The shift layout gives each shift `shift-<id>/`. The date layout gives the first shift of a day
# `<date>/` and each later one `<date>-shift-2/`, `<date>-shift-3/` and so on, so two shifts never
# share a punch list, a log or a receipt name. The name layout uses the shift's name instead of the
# date, and date-name both, as in `2026-09-25-archive-follow-ups/`; a shift with no name falls back
# to the date. A second shift under the same name takes `-shift-2` the same way. A folder records the shift it belongs to in
# `.shift-id`, `unknown` for a shift that ended without an id, and a shift filed again that day
# comes back to its own folder. An empty folder without that record is claimed; one that already
# holds records without it belongs to nobody we can name and is never claimed. A candidate that is
# a link or not a directory is returned as it is, for the caller to refuse.
ns_archive_dir() {
  local root tag=""
  root="$(ns_archive_root "$1")" || return 2
  # Filed shifts from teammates' clones meet in one Git history: on a site that shares its summaries,
  # each folder carries the start of its shift's id, or a fresh tag for a shift with none.
  if ns_site_shares "$1" summaries; then
    case "${3:-unknown}" in
      unknown) tag="$(ns_share_tag)" || return 2 ;;
      *) tag="$(printf '%s' "$3" | cut -c1-6)" ;;
    esac
  fi
  ns_named_dir "$root" "$(ns_archive "$1" layout)" "$2" "${3:-unknown}" "${4-}" "$tag"
}

# ns_site_shares <project-dir> <record> — status 0 when Git shares that record of the site: the site
# keeps a .gitignore of its own, as a shared site does, sits inside a Git repository, and Git's
# rules let the record in. Those rules are the only record of what a team shares; the shipped
# .nightshift/.gitignore is their default. A record is one of plans, decisions, rules, receipts or
# summaries. A site that keeps its own receipts repository shares nothing with the project's.
ns_site_shares() {
  local ns="$1/.nightshift" probe archive
  [ -d "$ns" ] && [ -f "$ns/.gitignore" ] && [ ! -e "$ns/.git" ] || return 1
  git -C "$ns" rev-parse --is-inside-work-tree >/dev/null 2>&1 || return 1
  case "$2" in
    plans) ns_layout_rel_at probe 3 plans || return 1; probe="$probe/plan.md" ;;
    decisions) ns_layout_rel_at probe 3 decisions || return 1; probe="$probe/thread.md" ;;
    rules) ns_layout_rel_at probe 3 rules || return 1 ;;
    receipts) ns_layout_rel_at probe 3 receipts || return 1; probe="${probe/\*/run}/receipt.md" ;;
    summaries)
      archive="$(ns_archive "$1" root)"
      [ -n "$archive" ] || ns_layout_rel_set archive "$ns" archive || return 1
      probe="$archive/shift/punch-list.md"
      ;;
    *) return 1 ;;
  esac
  ! (cd "$ns" && git check-ignore -q --no-index -- "$probe") 2>/dev/null
}

# ns_share_tag — six random lowercase hex digits naming one run or filed shift on a shared site.
ns_share_tag() {
  local t
  t="$(od -An -N3 -tx1 /dev/urandom 2>/dev/null | tr -d ' \n')"
  case "$t" in [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]) printf '%s' "$t" ;; *) return 1 ;; esac
}

# ns_run_is_local <nightshift-dir> <run> — status 0 when the run was worked in this clone: its private
# run folder, which Git never carries, is present. A teammate's run pulled through Git has none.
ns_run_is_local() {
  local rel dir
  ns_layout_rel_at rel 3 shift-log || return 1
  rel="${rel#runs/\*/}"
  dir="$(ns_layout_run_dir "$1" "$2")" || return 1
  [ -d "$1/$dir/${rel%/*}" ]
}

# ns_runs_layout <project-dir> — how a run folder is named: runs.layout in the rules file, one of
# the archive.layout values, `name` when unset.
ns_runs_layout() {
  local f v=""
  ns_layout_set f "$1/.nightshift" rules && [ -f "$f" ] && v="$(ns_rules_get_in "$f" runs layout)"
  case "$v" in date | shift | name | date-name) printf '%s' "$v" ;; *) printf 'name' ;; esac
}

# ns_run_dir <project-dir> <date> <shift-id> [<shift-name>] — the folder one run lives in under
# runs/, named and claimed exactly as an archive folder is, by runs.layout.
ns_run_dir() {
  local root dir tag=""
  root="$1/.nightshift/runs"
  [ ! -L "$root" ] || return 2
  mkdir -p "$root" 2>/dev/null || return 2
  # Teammates' runs of the same plan meet in one Git history, so on a site that shares its receipts
  # each run's folder carries a tag of its own.
  if ns_site_shares "$1" receipts; then
    tag="$(ns_share_tag)" || return 2
  fi
  dir="$(ns_named_dir "$root" "$(ns_runs_layout "$1")" "$2" "${3:-unknown}" "${4-}" "$tag")" || return 2
  # The shift layout names the folder without claiming it; a run needs it to exist.
  if [ ! -e "$dir" ] && [ ! -L "$dir" ]; then
    mkdir -p "$dir" 2>/dev/null || return 2
    printf '%s\n' "${3:-unknown}" >"$dir/.shift-id" 2>/dev/null || return 2
  fi
  printf '%s' "$dir"
}

# ns_named_base <layout> <date> <shift-id> [<shift-name>] — the first folder name a layout gives a
# shift, before any `-shift-N` a taken name adds: shift-<id>, the name's slug, <date>-<slug>, or the
# date for a shift with no name (and for the shift layout without an id).
ns_named_base() {
  local layout="$1" date="$2" id="${3:-unknown}" name="${4-}" slug=""
  if [ "$layout" = shift ] && [ "$id" != unknown ]; then
    printf 'shift-%s' "$id"
    return 0
  fi
  [ -z "$name" ] || slug="$(ns_receipt_slug "$name")"
  if [ -n "$slug" ]; then
    case "$layout" in
      name) printf '%s' "$slug"; return 0 ;;
      date-name) printf '%s-%s' "$date" "$slug"; return 0 ;;
    esac
  fi
  printf '%s' "$date"
}

# ns_named_dir <root> <layout> <date> <shift-id> [<shift-name>] [<tag>] — the folder under <root> one
# shift gets, by layout (date, shift, name or date-name), claimed for that shift as described above.
# A tag ends the name, as in `<slug>-<tag>`, so folders claimed in different clones never meet.
ns_named_dir() {
  local root="$1" layout="$2" date="$3" id="${4:-unknown}" name="${5-}" tag="${6-}" base dir n=1 owner
  if [ "$layout" = shift ] && [ "$id" != unknown ]; then
    printf '%s/shift-%s' "$root" "$id"
    return 0
  fi
  base="$root/$(ns_named_base "$layout" "$date" "$id" "$name")"
  [ -z "$tag" ] || base="$base-$tag"
  dir="$base"
  while :; do
    if [ -L "$dir" ] || { [ -e "$dir" ] && [ ! -d "$dir" ]; }; then
      printf '%s' "$dir"
      return 0
    fi
    if [ ! -e "$dir" ]; then
      mkdir -p "$dir" 2>/dev/null || return 2
      printf '%s\n' "$id" >"$dir/.shift-id" 2>/dev/null || return 2
      printf '%s' "$dir"
      return 0
    fi
    owner=""
    if [ -f "$dir/.shift-id" ] && [ ! -L "$dir/.shift-id" ]; then
      IFS= read -r owner <"$dir/.shift-id" || :
    elif [ ! -e "$dir/.shift-id" ] && [ -z "$(ls -A "$dir" 2>/dev/null)" ]; then
      printf '%s\n' "$id" >"$dir/.shift-id" 2>/dev/null || return 2
      owner="$id"
    fi
    if [ "$owner" = "$id" ]; then
      printf '%s' "$dir"
      return 0
    fi
    n=$((n + 1))
    dir="$base-shift-$n"
  done
}

# ns_archive_group <project-dir> <date> <shift-id> — the folder one shift files into. Once clock-out
# has claimed it, the ending marker names it and every later filing of that shift returns there,
# whatever day it runs; before that, or when the named folder is gone or is another shift's, it is
# resolved from the date, the id and the shift's name.
ns_archive_group() {
  local project="$1" id="${3:-unknown}" root folder="" owner="" name=""
  root="$(ns_archive_root "$project")" || return 2
  if [ "$(ns_ended_field "$project" shiftId)" = "$id" ]; then
    folder="$(ns_ended_field "$project" archiveFolder)"
    name="$(ns_ended_field "$project" shiftName)"
  fi
  case "$folder" in '' | */* | .*) folder="" ;; esac
  if [ -n "$folder" ] && [ -d "$root/$folder" ] && [ ! -L "$root/$folder" ] &&
    [ -f "$root/$folder/.shift-id" ] && [ ! -L "$root/$folder/.shift-id" ]; then
    IFS= read -r owner <"$root/$folder/.shift-id" || :
    if [ "$owner" = "$id" ]; then
      printf '%s/%s' "$root" "$folder"
      return 0
    fi
  fi
  [ -n "$name" ] || name="$(ns_shift_name "$(ns_layout_path "$project/.nightshift" punch-list)")"
  ns_archive_dir "$project" "$2" "$id" "$name"
}

# ns_archive_folder_of <project-dir> <shift-id> — the archive folder a shift with that id claimed, or
# nothing. A shift without an id owns no folder anyone can find by it.
ns_archive_folder_of() {
  local root d owner
  case "$2" in '' | unknown) return 0 ;; esac
  ns_ascii_only "$2" lower upper digit - || return 0
  root="$(ns_archive_root "$1")" || return 0
  for d in "$root"/*/; do
    d="${d%/}"
    { [ -d "$d" ] && [ ! -L "$d" ] && [ -f "$d/.shift-id" ] && [ ! -L "$d/.shift-id" ]; } || continue
    owner=""
    IFS= read -r owner <"$d/.shift-id" || :
    if [ "$owner" = "$2" ]; then
      printf '%s' "$d"
      return 0
    fi
  done
}

# ns_archived_policy <project-dir> <shift-id> — the shift policy filed for that shift: in the folder
# the ending marker names, then in any folder the shift claimed, at the path the policy has live
# (`run/shift-policy.json`, or `shift-policy.json` in the older layout), then under the
# `shift-policy-<id>.json` name earlier versions filed it by. Nothing when none is filed.
ns_archived_policy() {
  local project="$1" id="$2" root folder f
  case "$id" in '' | unknown) return 0 ;; esac
  ns_ascii_only "$id" hex - || return 0
  root="$(ns_archive_root "$project")" || return 0
  { [ -d "$root" ] && [ ! -L "$root" ]; } || return 0
  for folder in "$(ns_archive_group_if_claimed "$project" "$id")" "$(ns_archive_folder_of "$project" "$id")"; do
    [ -n "$folder" ] || continue
    for f in "$folder/run/shift-policy.json" "$folder/shift-policy.json" "$folder/shift-policy-$id.json"; do
      if [ -f "$f" ] && [ ! -L "$f" ]; then
        printf '%s' "$f"
        return 0
      fi
    done
  done
  f="$(find "$root" -type f -name "shift-policy-$id.json" -print 2>/dev/null | LC_ALL=C sort | head -n 1)"
  [ -z "$f" ] || printf '%s' "$f"
}

# ns_archive_group_if_claimed <project-dir> <shift-id> — the folder the ending marker names for that
# shift, only when it exists and that shift still owns it.
ns_archive_group_if_claimed() {
  local root folder owner=""
  [ "$(ns_ended_field "$1" shiftId)" = "$2" ] || return 0
  folder="$(ns_ended_field "$1" archiveFolder)"
  case "$folder" in '' | */* | .*) return 0 ;; esac
  root="$(ns_archive_root "$1")" || return 0
  { [ -f "$root/$folder/.shift-id" ] && [ ! -L "$root/$folder/.shift-id" ] && [ ! -L "$root/$folder" ]; } || return 0
  IFS= read -r owner <"$root/$folder/.shift-id" || :
  [ "$owner" = "$2" ] && printf '%s/%s' "$root" "$folder"
  return 0
}

# The link-repointing script the archive shares, resolved without dirname.
_NS_ARCHIVE_LINKS_AWK="${BASH_SOURCE[0]%/*}"
[ "$_NS_ARCHIVE_LINKS_AWK" != "${BASH_SOURCE[0]}" ] || _NS_ARCHIVE_LINKS_AWK=.
_NS_ARCHIVE_LINKS_AWK="$_NS_ARCHIVE_LINKS_AWK/../runtime/archive-links.awk"

# ns_archive_relocate <record> <filed> <group> <ns> — print <record> with its relative links
# repointed for where <filed> sits inside the archive folder <group>. A link to a record filed in
# <group> stays a sibling link; one to a record that stayed live climbs back to it.
ns_archive_relocate() {
  local record="$1" filed="$2" group="$3" ns="$4" rel from back="" archived awk_bin saved_ifs
  [ -f "$record" ] || return 1
  case "$filed" in "$group"/*) ;; *) return 1 ;; esac
  case "$group" in "$ns"/*) ;; *) return 1 ;; esac
  from="${filed#"$group"/}"
  case "$from" in */*) from="${from%/*}" ;; *) from="" ;; esac
  rel="${filed#"$ns"/}"
  rel="${rel%/*}"
  saved_ifs="$IFS"
  IFS=/
  # shellcheck disable=SC2086
  set -- $rel
  IFS="$saved_ifs"
  for _ in "$@"; do back="../$back"; done
  archived="$(cd "$group" 2>/dev/null && find . -type f ! -name '.*' ! -name '*.original.md' 2>/dev/null |
    sed 's#^\./##')"
  awk_bin="$(ns_rules_awk_bin)" || awk_bin="awk"
  NS_ARCHIVED_PATHS="$archived" "$awk_bin" -v back="$back" -v dir="$from" \
    -f "$_NS_ARCHIVE_LINKS_AWK" <"$record"
}

# ns_archive_same <source> <filed> [<group> <ns>] — status 0 when the filed copy is this record: the
# same bytes, or, given its archive folder, the source with its links repointed for the archive.
ns_archive_same() {
  local view
  [ -f "$1" ] && [ -f "$2" ] || return 1
  cmp -s "$1" "$2" && return 0
  [ $# -ge 4 ] || return 1
  view="$(mktemp)" || return 1
  if ns_archive_relocate "$1" "$2" "$3" "$4" >"$view" 2>/dev/null && cmp -s "$view" "$2"; then
    rm -f "$view"
    return 0
  fi
  rm -f "$view"
  return 1
}

# _ns_archive_missing_blocks <filed> <chunk> — print each entry of <chunk> that <filed> does not
# already hold, as whole lines. An entry is a top-level `- ` line with the lines under it, its
# `Default:` and `Rollback:` lines included; trailing blank lines are not part of it. Prints
# nothing when every entry is already filed; given /dev/null, prints every entry.
_ns_archive_missing_blocks() {
  awk -v filed="$1" -f "$NS_STATE_LIB/state-archive-missing-blocks.awk" "$2"
}

# _ns_archive_items <mode> <list> [id] — the punch list, read by item. `closed` prints the list less its
# open items; `ticked` prints only the ticked items, each with the lines under it; `open` prints the
# list less its ticked and stopped items, so a paused run can be staged again with its contract,
# gates and open items. `rest` keeps the contract, the ticked items and the stopped items, and
# drops the open ones, so a run whose open items were copied into a plan can be filed whole.
# `one` prints the item whose id is given, with the lines under it, up to the next top-level box
# or heading. `without` prints the list less that item.
_ns_archive_items() {
  awk -v mode="$1" -v id="${3:-}" -f "$NS_STATE_LIB/state-archive-items.awk" "$2"
}

# _ns_archive_insert_items <filed> <items> — <filed> with <items> added at the end of its
# `## Items` section.
_ns_archive_insert_items() {
  awk -v add="$2" -f "$NS_STATE_LIB/state-archive-insert-items.awk" "$1"
}

# ns_archive_punch_list <project-dir> <folder> <shift-id> <date> — file the ended shift's ticked
# items into its folder, at the path the list has live, then take them out of the live list.
#
# The filed list is the contract and the ticked items. Open items, and a stopped item, stay live
# with the contract, and only there. When nothing is open or stopped, the contract is filed with
# the items and the live list is removed. A later filing of the same shift adds the items ticked
# since. Prints the filed path, or nothing when an open list has no ticked item. Status 3 when a
# list with a different contract is already filed there; the live list is then left as it is.
ns_archive_punch_list() {
  local live live_rel dir="$2" ns="$1/.nightshift" dest tmp ticked open stopped view chunk missing
  ns_layout_set live "$ns" punch-list
  ns_layout_rel_set live_rel "$ns" punch-list
  [ -f "$live" ] && [ ! -L "$live" ] || return 0
  ticked="$(ns_punch_items "$live" | grep -c '^- \[[xX]\]')" || ticked=0
  open="$(ns_open_boxes "$live")" || return 2
  stopped="$(ns_stopped_boxes "$live")" || return 2
  # An open list with nothing ticked stays live, unfiled. A finished list still files its contract.
  if [ "$ticked" -eq 0 ] && { [ "$open" -gt 0 ] || [ "$stopped" -gt 0 ]; }; then
    return 0
  fi
  dest="$dir/$live_rel"
  ns_archive_dest "$dest" || return 2
  mkdir -p "${dest%/*}" 2>/dev/null || return 2
  view="$(mktemp)" || return 2
  chunk="$(mktemp)" || { rm -f "$view"; return 2; }
  missing="$(mktemp)" || { rm -f "$view" "$chunk"; return 2; }
  # The ticked items as they read from where they are filed: the check that they all landed.
  if ! { _ns_archive_items ticked "$live" >"$view" &&
    ns_archive_relocate "$view" "$dest" "$dir" "$ns" >"$chunk" 2>/dev/null; }; then
    rm -f "$view" "$chunk" "$missing"
    return 2
  fi
  if [ -e "$dest" ]; then
    # Only this shift's list takes more items: the contract filed there must be the live one.
    tmp="$(mktemp)" || { rm -f "$view" "$chunk" "$missing"; return 2; }
    if ! { _ns_archive_items closed "$live" >"$tmp" &&
      ns_archive_relocate "$tmp" "$dest" "$dir" "$ns" >"$view" 2>/dev/null; }; then
      rm -f "$tmp" "$view" "$chunk" "$missing"
      return 2
    fi
    rm -f "$tmp"
    if [ "$(awk '{ print } /^## Items[[:space:]]*\r?$/ { exit }' "$view")" != \
      "$(awk '{ print } /^## Items[[:space:]]*\r?$/ { exit }' "$dest")" ]; then
      rm -f "$view" "$chunk" "$missing"
      return 3
    fi
    _ns_archive_missing_blocks "$dest" "$chunk" >"$missing"
    if [ -s "$missing" ]; then
      if ! { _ns_archive_insert_items "$dest" "$missing" >"$view" && mv "$view" "$dest"; }; then
        rm -f "$view" "$chunk" "$missing"
        return 2
      fi
    fi
  else
    tmp="$(mktemp)" || { rm -f "$view" "$chunk" "$missing"; return 2; }
    if ! { _ns_archive_items closed "$live" >"$tmp" &&
      ns_archive_relocate "$tmp" "$dest" "$dir" "$ns" >"$view" 2>/dev/null && mv "$view" "$dest"; }; then
      rm -f "$tmp" "$view" "$chunk" "$missing" "$dest"
      return 2
    fi
    rm -f "$tmp"
  fi
  # Nothing leaves the live list until every ticked item reads back from the filed one.
  _ns_archive_missing_blocks "$dest" "$chunk" >"$missing"
  if [ -s "$missing" ]; then
    rm -f "$view" "$chunk" "$missing"
    return 2
  fi
  rm -f "$view" "$chunk" "$missing"
  # Nothing open and nothing stopped: the contract was filed with the items and does not stay live.
  if [ "$open" -eq 0 ] && [ "$stopped" -eq 0 ]; then
    rm -f "$live" || return 2
    printf '%s' "$dest"
    return 0
  fi
  tmp="$live.tmp.$$"
  awk -f "$NS_STATE_LIB/state-archive-punch-list.awk" "$live" >"$tmp" 2>/dev/null || { rm -f "$tmp"; return 2; }
  mv "$tmp" "$live" || { rm -f "$tmp"; return 2; }
  printf '%s' "$dest"
}

# ns_archive_file_journal <project-dir> <folder> — move the shift log into the folder at the path it
# has live and start the live one again under the same heading. A journal already filed there keeps
# every line and gains the ones written since, so a shift filed twice loses nothing. Prints the
# filed path, or nothing when the log holds no line past its heading.
ns_archive_file_journal() {
  local live rel dest head tmp
  ns_layout_set live "$1/.nightshift" shift-log
  ns_layout_rel_set rel "$1/.nightshift" shift-log
  [ -f "$live" ] && [ ! -L "$live" ] || return 0
  head="# Shift Log"
  IFS= read -r tmp <"$live" || :
  tmp="${tmp%$'\r'}"
  case "$tmp" in '# '*) head="$tmp" ;; esac
  [ -n "$(awk -v head="$head" 'NR == 1 && $0 == head { next } /[^[:space:]]/ { print; exit }' "$live")" ] || return 0
  dest="$2/$rel"
  ns_archive_dest "$dest" || return 2
  mkdir -p "${dest%/*}" 2>/dev/null || return 2
  tmp="$dest.tmp.$$"
  if [ -f "$dest" ]; then
    { cat "$dest" && awk -v head="$head" 'NR == 1 && $0 == head { next } { print }' "$live"; } >"$tmp" 2>/dev/null ||
      { rm -f "$tmp"; return 2; }
  else
    cp "$live" "$tmp" 2>/dev/null || { rm -f "$tmp"; return 2; }
  fi
  mv "$tmp" "$dest" || { rm -f "$tmp"; return 2; }
  printf '%s\n' "$head" >"$live" || return 2
  printf '%s' "$dest"
}

# ns_archive_automatic <project-dir> — status 0 when the owner asked for filing at clock-out.
# Filing is a copy; it never implies deleting anything.
ns_archive_automatic() {
  [ "$(ns_archive "$1" automatic)" = true ]
}

# The dispositions Archive files. An inbox entry that carries one after a ` · ` separator is
# closed; one without is open and waits for the owner. The morning receipt reads the same list, and
# the snag-log template names it.
NS_REVIEW_DISPOSITIONS='fixed|ignored|answered|rejected-because|accepted-tradeoff'

# The inbox reader's awk half sits next to this file, resolved without dirname.
_NS_INBOX_AWK="${BASH_SOURCE[0]%/*}"
[ "$_NS_INBOX_AWK" != "${BASH_SOURCE[0]}" ] || _NS_INBOX_AWK=.
_NS_INBOX_AWK="$_NS_INBOX_AWK/inbox-entries.awk"

# ns_inbox_strays <file> — `<line>\t<text>` for each paragraph below the rule of a parking lot or
# snag log: text that is not a `- ` bullet, which Archive never files.
ns_inbox_strays() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  awk -v op=strays -f "$_NS_INBOX_AWK" "$1"
}

# ns_inbox_keys <nightshift-dir> <parking-lot|snag-log> — the key of every entry, one per line.
# Nothing when the file is missing or is a symlink. The parking lot is the decision files when
# the workspace keeps them, and the parking-lot page otherwise.
ns_inbox_keys() {
  local file
  if [ "$2" = parking-lot ]; then
    ns_parking_entries file "$1" || return 0
  else
    file="$(ns_layout_path "$1" "$2")" || return 0
  fi
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  awk -v op=keys -f "$_NS_INBOX_AWK" "$file"
}

# _ns_inbox_unseen_keys <nightshift-dir> <parking-lot|snag-log> — keys not yet in inbox-seen.
# When that file is missing, every current key counts as already seen.
_ns_inbox_unseen_keys() {
  local seen
  seen="$(ns_usage_dir "$1")/inbox-seen"
  [ -f "$seen" ] && [ ! -L "$seen" ] || return 0
  ns_inbox_keys "$1" "$2" | awk -v kind="$2" -v seen="$seen" -f "$NS_STATE_LIB/state-inbox-unseen-keys.awk"
}

# _ns_inbox_remember <nightshift-dir> <kind> <keys-file> — append those keys to inbox-seen.
_ns_inbox_remember() {
  local seen key
  [ -s "$3" ] || return 0
  seen="$(ns_usage_dir "$1")/inbox-seen"
  [ -f "$seen" ] && [ ! -L "$seen" ] || return 0
  while IFS= read -r key; do
    [ -n "$key" ] || continue
    printf '%s\t%s\n' "$2" "$key" >>"$seen" || return 1
  done <"$3"
}

# ns_snag_open_lines <snag-log> — `<line> TAB <first line>` for each entry that carries none of the
# five dispositions Archive files: the entries that stay live and wait for the owner.
ns_snag_open_lines() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  awk -v op=openlines -v dispositions="$NS_REVIEW_DISPOSITIONS" -f "$_NS_INBOX_AWK" "$1" | tr -d '\r'
}

# ns_archive_review_label <folder-name> <shift-id> <layout> — what a Filed pointer is labelled: the
# shift id in the shift layout, the folder's own name otherwise (`2026-09-09`, `2026-09-09-shift-2`,
# `2026-09-09-archive-follow-ups`), so two shifts on one day are told apart.
ns_archive_review_label() {
  if [ "$3" = shift ] && [ -n "$2" ] && [ "$2" != unknown ]; then
    printf '%s' "$2"
  else
    printf '%s' "$1"
  fi
}

# ns_archive_pointer_line <label> <relpath>
ns_archive_pointer_line() {
  printf 'Filed: [%s](%s)' "$1" "$2"
}

# ns_carry_open_decisions <ns> — move each unanswered decision file, unchanged, into the project
# inbox. A file already there with the same bytes is dropped from the run; a different file is
# left in the run and named. Status 2 when a move fails.
ns_carry_open_decisions() {
  local ns="$1" src dest f base status
  ns_layout_set src "$ns" parked || return 0
  [ -d "$src" ] && [ ! -L "$src" ] || return 0
  ns_layout_set dest "$ns" project-decisions || return 0
  [ ! -L "$dest" ] || return 2
  for f in "$src"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    _ns_record_is_notice "$f" && continue
    status="$(ns_record_header_get "$f" status)"
    case "$status" in '' | open) ;; *) continue ;; esac
    base="${f##*/}"
    if [ -L "$dest/$base" ]; then
      printf 'archive-receipts: kept %s: inbox/decisions/%s is a symlink\n' "${f#"$ns"/}" "$base" >&2
      continue
    fi
    if [ -e "$dest/$base" ]; then
      if [ -f "$dest/$base" ] && cmp -s "$f" "$dest/$base"; then
        rm -f "$f" || return 2
      else
        printf 'archive-receipts: kept %s: inbox/decisions/%s already holds a different file\n' \
          "${f#"$ns"/}" "$base" >&2
      fi
      continue
    fi
    mkdir -p "$dest" || return 2
    mv "$f" "$dest/$base" || return 2
  done
  return 0
}

# _ns_carry_snag_flush <block> <first> <dest> <out> — append one open entry unless its first line
# is already on the project log.
_ns_carry_snag_flush() {
  [ -n "$1" ] || return 0
  if [ -f "$3" ] && grep -qxF -- "$2" "$3"; then
    return 0
  fi
  printf '%s\n' "$1" >>"$4"
}

# ns_carry_open_snags <ns> — move each open snag entry onto the project snag log and take it out
# of the run's log. Handled entries stay. Status 2 when a write fails.
ns_carry_open_snags() {
  local ns="$1" live dest tmp open parent line block first out failed
  ns_layout_set live "$ns" snag-log || return 0
  [ -f "$live" ] && [ ! -L "$live" ] || return 0
  ns_layout_set dest "$ns" project-snag-log || return 0
  [ ! -L "$dest" ] || return 2
  parent="${dest%/*}"
  [ ! -L "$parent" ] || return 2
  tmp="$(mktemp)" || return 2
  open="$(mktemp)" || { rm -f "$tmp"; return 2; }
  out="$(mktemp)" || { rm -f "$tmp" "$open"; return 2; }
  if ! awk -v op=lift -v filed="$open" -v dispositions="$NS_REVIEW_DISPOSITIONS" \
    -f "$_NS_INBOX_AWK" "$live" >"$tmp"; then
    rm -f "$tmp" "$open" "$out"
    return 2
  fi
  if [ ! -s "$open" ]; then
    rm -f "$tmp" "$open" "$out"
    return 0
  fi
  mkdir -p "$parent" || { rm -f "$tmp" "$open" "$out"; return 2; }
  if [ ! -e "$dest" ]; then
    printf '# Snag Log\n\n---\n\n' >"$dest" || { rm -f "$tmp" "$open" "$out"; return 2; }
  fi
  block=""
  first=""
  failed=0
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
      '- '*)
        _ns_carry_snag_flush "$block" "$first" "$dest" "$out" || failed=1
        [ "$failed" -eq 0 ] || break
        block="$line"
        first="$line"
        ;;
      *)
        block="${block}
${line}"
        ;;
    esac
  done <"$open"
  [ "$failed" -eq 0 ] || { rm -f "$tmp" "$open" "$out"; return 2; }
  _ns_carry_snag_flush "$block" "$first" "$dest" "$out" || { rm -f "$tmp" "$open" "$out"; return 2; }
  if [ -s "$out" ]; then
    [ -z "$(tail -c 1 "$dest" 2>/dev/null)" ] || printf '\n' >>"$dest"
    if [ -n "$(tail -n 1 "$dest" | tr -d '[:space:]')" ]; then
      printf '\n' >>"$dest"
    fi
    cat "$out" >>"$dest" || { rm -f "$tmp" "$open" "$out"; return 2; }
  fi
  mv "$tmp" "$live" || { rm -f "$tmp" "$open" "$out"; return 2; }
  rm -f "$open" "$out"
  return 0
}

# _ns_archive_answered <ns> <folder> — move every answered decision file into the shift's folder, at
# the path it has live. An open one stays.
_ns_archive_answered() {
  local dir rel f
  ns_layout_set dir "$1" parked && ns_layout_rel_set rel "$1" parked || return 0
  for f in "$dir"/*.md; do
    [ -f "$f" ] && [ ! -L "$f" ] || continue
    case "$(ns_record_header_get "$f" status)" in '' | open) continue ;; esac
    ns_archive_dest "$2/$rel/${f##*/}" && mkdir -p "$2/$rel" || return 2
    [ -e "$2/$rel/${f##*/}" ] || mv "$f" "$2/$rel/" || return 2
  done
}

# ns_archive_page_stub <file> — status 0 when nothing of the owner's is left in the page: no entry,
# and no paragraph below its rule (anywhere, when it has none). Headings, the template's text above
# the rule, `---` lines, `Filed:` pointers and `(empty)` markers are not the owner's, so a page
# written from any version of the template counts.
ns_archive_page_stub() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  [ -z "$(awk -v op=keys -f "$_NS_INBOX_AWK" "$1")" ] || return 1
  [ -z "$(awk -v op=strays -f "$_NS_INBOX_AWK" "$1")" ]
}

# ns_archive_file_review_source <project> <parking-lot|snag-log|plan-record> <folder> <label> [all] —
# file the handled entries of the live review file into the shift's folder, at the path it has live,
# then take them out of the live file and leave one pointer to the filed copy, written relative to
# the live file. A plan-record entry is handled once it is captured or dropped.
# Entries still open stay live, and only there: they wait for the owner. `all` files every entry
# and removes the live file; a finished run keeps neither an open snag nor an unanswered decision.
# A page with no entry left is removed only when it is a stub. A paragraph a person wrote stays.
# A file with no handled entry files nothing. A later filing of the same shift adds the entries
# handled since.
ns_archive_file_review_source() {
  local project="$1" key="$2" group="$3" label="$4" whole="${5:-}"
  local ns live rel dest tmp filed chunk view missing ptr prel dispositions="$NS_REVIEW_DISPOSITIONS"
  [ "$key" != plan-record ] || dispositions="$NS_PLAN_RECORD_CLOSED"
  if [ "$whole" = all ] && [ "$key" != plan-record ]; then
    dispositions='*'
  fi
  ns="$project/.nightshift"
  ns_layout_set live "$ns" "$key" || return 2
  ns_layout_rel_set rel "$ns" "$key" || return 2
  [ "$key" != parking-lot ] || _ns_archive_answered "$ns" "$group" || return 2
  [ -f "$live" ] && [ ! -L "$live" ] || return 0
  if ! grep -v '^- Filed:' "$live" | grep -q '^- '; then
    if [ "$whole" = all ] && [ "$key" != plan-record ] && ns_archive_page_stub "$live"; then
      rm -f "$live" || return 2
    fi
    return 0
  fi
  dest="$group/$rel"
  case "$dest" in
    "$ns"/*) ;;
    *) return 2 ;;
  esac
  ns_archive_dest "$dest" || return 2
  tmp="$(mktemp)" || return 2
  filed="$(mktemp)" || { rm -f "$tmp"; return 2; }
  awk -v op=file -v filed="$filed" -v dispositions="$dispositions" -f "$_NS_INBOX_AWK" \
    "$live" >"$tmp" || {
    rm -f "$tmp" "$filed"
    return 2
  }
  if [ ! -s "$filed" ]; then
    rm -f "$tmp" "$filed"
    return 0
  fi
  chunk="$(mktemp)" || { rm -f "$tmp" "$filed"; return 2; }
  view="$(mktemp)" || { rm -f "$tmp" "$filed" "$chunk"; return 2; }
  missing="$(mktemp)" || { rm -f "$tmp" "$filed" "$chunk" "$view"; return 2; }
  # The handled entries as they read from where they are filed: the check that they all landed.
  if ! ns_archive_relocate "$filed" "$dest" "$group" "$ns" >"$chunk" 2>/dev/null ||
    ! mkdir -p "${dest%/*}" 2>/dev/null; then
    rm -f "$tmp" "$filed" "$chunk" "$view" "$missing"
    return 2
  fi
  if [ -e "$dest" ]; then
    _ns_archive_missing_blocks "$dest" "$chunk" >"$missing"
    if [ -s "$missing" ]; then
      if ! { { cat "$dest"; [ -z "$(tail -c 1 "$dest")" ] || printf '\n'; cat "$missing"; } >"$view" &&
        mv "$view" "$dest"; }; then
        rm -f "$tmp" "$filed" "$chunk" "$view" "$missing"
        return 2
      fi
    fi
  else
    # A first filing carries the file's heading, down to its `---` rule, above the entries.
    if ! { {
      awk -f "$NS_STATE_LIB/state-archive-file-review-source.awk" "$live"
      printf '\n'
      _ns_archive_missing_blocks /dev/null "$filed"
    } >"$view" && ns_archive_relocate "$view" "$dest" "$group" "$ns" >"$missing" 2>/dev/null &&
      mv "$missing" "$dest"; }; then
      rm -f "$tmp" "$filed" "$chunk" "$view" "$missing" "$dest"
      return 2
    fi
  fi
  # Nothing leaves the live file until every handled entry reads back from the filed one.
  _ns_archive_missing_blocks "$dest" "$chunk" >"$missing"
  if [ -s "$missing" ]; then
    rm -f "$tmp" "$filed" "$chunk" "$view" "$missing"
    return 2
  fi
  rm -f "$filed" "$chunk" "$view" "$missing"
  # A finished run files every entry and keeps no live copy, pointer included.
  if [ "$whole" = all ] && [ "$key" != plan-record ]; then
    rm -f "$tmp" "$live" || { rm -f "$tmp"; return 2; }
    return 0
  fi
  prel="$(ns_relative_path "${live%/*}" "$dest")"
  case "$prel" in
    '' | /*)
      rm -f "$tmp"
      return 2
      ;;
  esac
  ptr="$(ns_archive_pointer_line "$label" "$prel")"
  if ! grep -qxF "$ptr" "$tmp"; then
    # One blank line before the pointer, never two.
    [ -z "$(tail -n 1 "$tmp" | tr -d '[:space:]')" ] || printf '\n' >>"$tmp"
    printf '%s\n' "$ptr" >>"$tmp"
  fi
  mv "$tmp" "$live" || {
    rm -f "$tmp"
    return 2
  }
  return 0
}

# ns_archive_check_review_pointers <project> — one snag per missing Filed: target. A pointer is
# read relative to the file that carries it and must stay inside the state directory.
ns_archive_check_review_pointers() {
  local project="$1" ns live dest rel line snag key
  ns="$project/.nightshift"
  ns_layout_set snag "$ns" snag-log
  for key in snag-log parking-lot plan-record; do
    ns_layout_set live "$ns" "$key"
    { [ -f "$live" ] && [ ! -L "$live" ]; } || continue
    while IFS= read -r line || [ -n "$line" ]; do
      printf '%s\n' "$line" | grep -qE '^Filed: \[[^]]+\]\([^)]+\)$' || continue
      rel="${line#*']('}"
      rel="${rel%')'}"
      [ -n "$rel" ] || continue
      dest=""
      case "$rel" in
        /*) ;;
        *)
          dest="$(ns_normalize_path "${live%/*}/$rel")"
          case "$dest" in "$ns"/*) ;; *) dest="" ;; esac
          ;;
      esac
      if [ -n "$dest" ] && [ -f "$dest" ] && [ ! -L "$dest" ]; then
        continue
      fi
      if [ -f "$snag" ] && grep -qF "broken archive pointer · $rel " "$snag"; then
        continue
      fi
      if [ ! -f "$snag" ]; then
        ns_layout_parent "$ns" snag-log || return 2
        printf '# Snag Log\n\n' >"$snag" || return 2
      fi
      printf -- '- broken archive pointer · %s is not a readable file\n' "$rel" >>"$snag"
    done <"$live"
  done
  return 0
}

# ns_archive_file_review_records <project> <folder> <label> — the review files and the plan record, then
# a check of every pointer they carry. Status 3 when either kept its handled entries live; 2 when filing failed.
ns_archive_file_review_records() {
  local rc=0 one
  for one in snag-log parking-lot plan-record; do
    ns_archive_file_review_source "$1" "$one" "$2" "$3"
    case "$?" in
      0) ;;
      3) rc=3 ;;
      *) return 2 ;;
    esac
  done
  ns_archive_check_review_pointers "$1" || return 2
  return "$rc"
}

# ns_handoff <project-dir> <field> — one field of the handoff block, or empty when the file says
# nothing. Presentation only: none of it decides whether a check ran.
ns_handoff() {
  ns_policy_pref "$1" handoff "$2"
}

# ns_handoff_enabled <project-dir> — status 0 unless the owner turned the page off. A shift that
# writes no page still keeps every factual record it made.
ns_handoff_enabled() {
  [ "$(ns_handoff "$1" enabled)" != false ]
}

# ns_handoff_view <project-dir> — the configured reader, or owner.
ns_handoff_view() {
  local v
  v="$(ns_handoff "$1" view)"
  case "$v" in
    owner | reviewer | release | artifact) printf '%s' "$v" ;;
    *) printf 'owner' ;;
  esac
}

# ns_recovery_launch_scope <project-dir> — the owner's recovery preference, read from the rules
# file on every call. A shift snapshot freezes every other preference, but this one is how the
# owner authorizes revival of the night already running, so a change is visible on the next wake.
# Legacy host-grant remains readable so the resolver can refuse it explicitly. A setting the owner
# never wrote (no rules file, no recovery block, no launchScope) is the built-in default. An
# unrecognised value, or a rules file that cannot be parsed, inherits, which refuses an
# unattended revival rather than guess. A Nightshift file that could not be opened is
# unavailable:missing-file — that is a failure to read the setting, not a default, and
# NS_RECOVERY_MISSING_FILE names the file.
ns_recovery_launch_scope() {
  local v="" pref_out="" rules="" unreadable=0
  NS_RECOVERY_MISSING_FILE=""
  NS_RULES_ERR=""
  if [ -n "${NIGHTSHIFT_LAUNCH_SCOPE:-}" ]; then
    v="$NIGHTSHIFT_LAUNCH_SCOPE"
  else
    # Redirect, do not capture in a subshell: a missing Nightshift file is recorded in
    # NS_RULES_ERR, which a command substitution would discard.
    ns_layout_set rules "$1/.nightshift" rules || rules=""
    pref_out="$(mktemp "${TMPDIR:-/tmp}/ns-scope.XXXXXX")" || pref_out=""
    if [ -n "$pref_out" ]; then
      if [ -n "$rules" ] && [ -f "$rules" ]; then
        ns_rules_get_in "$rules" recovery launchScope >"$pref_out" || true
      fi
      v="$(tr -d '\r\n' <"$pref_out")"
      rm -f "$pref_out"
    elif [ -n "$rules" ] && [ -f "$rules" ]; then
      v="$(ns_rules_get_in "$rules" recovery launchScope)" || v=""
    fi
    case "$NS_RULES_ERR" in
      "Nightshift file missing: "*)
        NS_RECOVERY_MISSING_FILE="${NS_RULES_ERR#Nightshift file missing: }"
        ;;
      '' | missing) ;;
      *) unreadable=1 ;;
    esac
  fi
  case "$v" in
    host-default | host-grant | inherit-recorded-scope) printf '%s' "$v"; return 0 ;;
  esac
  if [ -n "$NS_RECOVERY_MISSING_FILE" ]; then
    printf 'unavailable:missing-file:%s' "$NS_RECOVERY_MISSING_FILE"
    return 0
  fi
  if [ -z "$v" ] && [ "$unreadable" -eq 0 ]; then
    ns_json_text "$(ns_policy_builtin recovery.launchScope)"
    return 0
  fi
  printf 'inherit-recorded-scope'
}

# ns_launch_scope_supported <host> <scope> — true when the host can actually be asked to start a
# session at that scope. A recorded scope is only useful if a revival can name it on the command
# line, so this is the vocabulary the watchmen are allowed to pass through, and nothing else
# reaches a native flag.
ns_launch_scope_supported() {
  [ -n "$2" ] && ns_list_has "$2" "$(ns_host_field "$1" LAUNCH_SCOPES 2>/dev/null)"
}

# ns_launch_observed <host> — the execution scope this session is running under, in the host's own
# words, and whether the host actually told us. Read only from what the host already exposes; a
# scope nobody reported is unavailable, never assumed.
#
# This reader observes Codex's sandbox environment and explicit bypass flags in ancestor process
# arguments. It does not infer a session's effective permission rules from host configuration.
_ns_scan_process_scope() {
  local pid="$1" hops=0 args
  while [ -n "$pid" ] && [ "$pid" != 0 ] && [ "$pid" != 1 ] && [ "$hops" -lt 16 ]; do
    args="$(ps -o args= -p "$pid" 2>/dev/null)" || break
    case "$args" in
      *dangerously-skip-permissions* | *bypass-permissions*)
        printf '%s\tobserved' 'dangerously-skip-permissions'
        return 0
        ;;
    esac
    pid="$(ps -o ppid= -p "$pid" 2>/dev/null | tr -d '[:space:]')"
    hops=$((hops + 1))
  done
  return 1
}

ns_launch_observed() {
  local name
  for name in $(ns_host_field "$1" SCOPE_ENV 2>/dev/null); do
    if [ -n "${!name:-}" ]; then
      printf '%s\tobserved' "${!name}"
      return 0
    fi
  done
  for name in $(ns_host_field "$1" SCOPE_FROM_ARGS 2>/dev/null); do
    [ -n "${!name:-}" ] || continue
    _ns_scan_process_scope "$$" && return 0
    break
  done
  printf 'unknown\tunavailable'
}

# ns_recovery_effective_scope <project-dir> <host> — restore a recorded restricted sandbox or
# use independently configured host defaults. Unknown scopes and legacy broad grants refuse.
# host-default is an explicit choice, not a claim to reproduce the original session's scope.
ns_recovery_effective_scope() {
  local configured recorded provenance
  configured="$(ns_recovery_launch_scope "$1")"
  case "$configured" in
    unavailable:missing-file:*)
      printf '%s' "$configured"
      return 0
      ;;
    host-grant)
      printf 'unavailable:host-grant'
      return 0
      ;;
    host-default)
      printf 'host-default'
      return 0
      ;;
  esac
  _ns_policy_load_shift "$1"
  case "$NS_POLICY_SHIFT_STATE" in
    ok) ;;
    missing-file)
      printf 'unavailable:missing-file:%s' "$NS_POLICY_MISSING_FILE"
      return 0
      ;;
    absent)
      printf 'unavailable:unrecorded'
      return 0
      ;;
    *)
      printf 'unavailable:unreadable'
      return 0
      ;;
  esac
  recorded="$(ns_policy_launch "$1" scope 2>/dev/null)" || recorded=""
  provenance="$(ns_policy_launch "$1" provenance 2>/dev/null)" || provenance=""
  if [ "$provenance" = observed ] && [ -n "$recorded" ] && [ "$recorded" != unknown ]; then
    if ns_launch_scope_supported "$2" "$recorded"; then
      printf 'recorded:%s' "$recorded"
    else
      printf 'unavailable:unsupported:%s' "$recorded"
    fi
    return 0
  fi
  printf 'unavailable:unrecorded'
}

# ns_recovery_refusal <effective-scope> — the one sentence that says why a revival is refused.
# Status 1 for a scope that is not a refusal.
ns_recovery_refusal() {
  case "$1" in
    unavailable:host-grant)
      printf 'host-grant is no longer supported; configure permissions directly in the host and choose host-default for recovery'
      ;;
    unavailable:unrecorded)
      printf 'the host named no scope for the session this shift was started in, so there is nothing to inherit and no way to show a revival would be no broader'
      ;;
    unavailable:unreadable)
      printf 'the policy that records the launch scope cannot be read, so what this shift was started under is unknown'
      ;;
    unavailable:missing-file:*)
      printf 'Nightshift file missing: %s' "${1#unavailable:missing-file:}"
      ;;
    unavailable:unsupported:*)
      printf "the shift was started under '%s', which Nightshift does not restore automatically" "${1#unavailable:unsupported:}"
      ;;
    *) return 1 ;;
  esac
}

# ns_recovery_repair <project-dir> <effective-scope> — the second sentence after a refusal.
# Never tells the owner to set a value the rules file already has.
ns_recovery_repair() {
  local rules configured
  rules="$(ns_layout_name "$1/.nightshift" rules)"
  case "$2" in
    unavailable:missing-file:*)
      printf 'Nightshift file missing: %s' "${2#unavailable:missing-file:}"
      ;;
    *)
      configured="$(ns_recovery_launch_scope "$1")"
      case "$configured" in
        host-default)
          printf 'recovery.launchScope is already host-default in %s' "$rules"
          ;;
        unavailable:missing-file:*)
          printf 'Nightshift file missing: %s' "${configured#unavailable:missing-file:}"
          ;;
        *)
          printf 'Resume the shift yourself, or configure permissions directly in the host and set recovery.launchScope to host-default in %s' "$rules"
          ;;
      esac
      ;;
  esac
}

# ns_recovery_is_terminal <effective-scope> — unrecorded and unsupported stay refused until the
# owner changes recovery.launchScope. Other refusals can clear on their own.
ns_recovery_is_terminal() {
  case "$1" in
    unavailable:unrecorded | unavailable:unsupported:*) return 0 ;;
  esac
  return 1
}

ns_reason_detail() {
  sed -n '2p' "$(ns_layout_path "$1" watch-reason)" 2>/dev/null | tr -d '\r'
}

# ns_watchman_recovery_hold <ns> <project> <host>
# 0 already stuck, stay quiet · 2 newly stuck (reason and one notice written; the scope is the
# reason detail) · 1 not terminal, and a previous stuck marker is cleared.
ns_watchman_recovery_hold() {
  local ns="$1" project="$2" host="$3" scope prev detail reason_file sentence
  scope="$(ns_recovery_effective_scope "$project" "$host")"
  prev="$(ns_reason_code "$ns" 2>/dev/null || true)"
  reason_file="$(ns_layout_path "$ns" watch-reason 2>/dev/null || true)"
  detail=""
  if [ -n "$reason_file" ] && [ -f "$reason_file" ]; then
    detail="$(ns_reason_detail "$ns")"
  fi
  if ns_recovery_is_terminal "$scope"; then
    if [ "$prev" = recovery-stuck ] && [ "$detail" = "$scope" ]; then
      return 0
    fi
    ns_record_reason "$ns" recovery-stuck "$scope"
    sentence="$(ns_recovery_refusal "$scope")"
    ns_watchman_park "$ns" "unattended revival and watchman clock-out are stuck: ${sentence}. $(ns_recovery_repair "$project" "$scope")"
    return 2
  fi
  if [ "$prev" = recovery-stuck ] && [ -n "$reason_file" ]; then
    rm -f "$reason_file"
  fi
  return 1
}

# ns_recovery_stuck_sentence <ns> — the status and Doctor line, or empty when revival is not stuck.
ns_recovery_stuck_sentence() {
  local code detail sentence
  code="$(ns_reason_code "$1" 2>/dev/null || true)"
  [ "$code" = recovery-stuck ] || return 0
  detail="$(ns_reason_detail "$1")"
  sentence="$(ns_recovery_refusal "$detail" 2>/dev/null || true)"
  [ -n "$sentence" ] || return 0
  printf 'unattended revival and watchman clock-out are stuck: %s' "$sentence"
}

# toolDeny requires exact key matching. The shipped reader accepts the template's
# object-of-strings shape and nothing else. Malformed input fails closed.
ns_tool_rules() { # $1 = project dir, $2 = session override
  local f raw
  ns_layout_set f "$1/.nightshift" rules
  if [ -n "$2" ]; then
    raw="$2"
    ns_rules_map_parse "$raw" || {
      printf '%s' '__nightshift_invalid_tool_rules__'
      return
    }
    printf '%s' "$raw"
    return
  fi
  [ -f "$f" ] || return 0
  ns_rules_load "$f" || {
    printf '%s' '__nightshift_invalid_tool_rules__'
    return
  }
  ns_rules_tool_deny_json "$f"
}

# The punch list's `## Items` heading is the boundary between the owner's contract and the work.
# A checkbox above it is prose — an example, a note — and holds nobody. Both the gate and the
# watchman must agree on that boundary: a watchman counting a different range would keep reviving
# a shift the gate considers finished. One implementation is how they cannot disagree.
ns_items_section() { sed -n '/^## Items[[:space:]]*$/,$p' "$1" 2>/dev/null; }

# A count is a verdict about how much work is open, so it is either a number or a failure —
# never a silent zero. An absent list is the one honest zero: there is no work because there is
# no list. Everything else that can go wrong — the file exists but cannot be read, sed or grep is
# missing from a stripped PATH, the ERE is rejected — returns non-zero and prints nothing, and
# callers hold the site armed and the gate shut on that.
#
# grep -c prints the count AND exits 1 on zero matches, so status 1 is a real answer here and
# only status 2 and up is an error. The pipeline is split so the reader's status is its own.
ns_count_boxes() { # $1 = punch list, $2 = ERE for the box state
  local section n rc
  [ -e "$1" ] || { printf '0'; return 0; }
  [ -r "$1" ] || return 1
  section="$(ns_items_section "$1")" || return 1
  n="$(printf '%s\n' "$section" | grep -cE "$2" 2>/dev/null)"
  rc=$?
  [ "$rc" -le 1 ] || return 1
  case "$n" in
    '' | *[!0-9]*) return 1 ;;
  esac
  printf '%s' "$n"
}

ns_open_boxes()   { ns_count_boxes "$1" '^[[:space:]]*-[[:space:]]*\[[[:space:]]\]'; }
ns_ticked_boxes() { ns_count_boxes "$1" '^[[:space:]]*-[[:space:]]*\[[xX]\]'; }
# ns_stopped_boxes <punch-list> — items closed at their hard budget without being done, `- [-]`.
ns_stopped_boxes() { ns_count_boxes "$1" '^[[:space:]]*-[[:space:]]*\[-\]'; }

# Work orders have no ## Items heading. Count every top-level open box in the file.
ns_open_boxes_file() {
  local n
  n="$(grep -cE '^[[:space:]]*-[[:space:]]*\[[[:space:]]\]' "$1" 2>/dev/null || true)"
  printf '%s' "${n:-0}"
}

# Drafting table: the fenced item-shape example sits above the first --- rule.
ns_open_drafts() {
  [ -f "$1" ] || { printf '0'; return 0; }
  awk -f "$NS_STATE_LIB/state-open-drafts.awk" "$1"
}

# Watchman reason codes — one token, no transcript. Written to .nightshift/run/.watch-reason
# (line 1 = code, line 2 = optional non-sensitive detail). Status and Doctor render the same
# labels. Adding a code here is the contract; callers must not invent ad-hoc strings.
ns_reason_label() {
  case "$1" in
    completed) printf 'shift completed' ;;
    owner-stop) printf 'owner stop-work order' ;;
    owner-disarm) printf 'shift disarmed - the armed marker is gone' ;;
    stale-pid) printf 'recorded process is stale' ;;
    invalid-session) printf 'session identity is missing or unreadable' ;;
    exhausted-retry) printf 'revival retries exhausted this wake' ;;
    unknown-wedge) printf 'session looks wedged without a verified error signature' ;;
    revived) printf 'session revived into its own conversation' ;;
    stand-down) printf 'watchman stood down' ;;
    wrong-host) printf 'watchman stood down - shift belongs to another host' ;;
    deadline) printf 'quitting time passed' ;;
    clean-session-end) printf 'owner closed the session' ;;
    esc-standby) printf 'standing by - owner interrupt in the transcript' ;;
    silent-standby) printf 'standing by - session alive and quiet' ;;
    api-error) printf 'session stopped on an API error - reviving' ;;
    usage-limit) printf 'waiting for the usage limit to reset' ;;
    idle-after-limit) printf 'conversation idle after a usage limit' ;;
    non-resumable-session) printf 'recorded Codex identity cannot be resumed' ;;
    unreadable-rules) printf 'rules file missing or incomplete' ;;
    fresh-fallback) printf 'fresh session - punch list is the handover' ;;
    unsupported-state) printf 'workspace state-version is unsupported' ;;
    recovery-scope-unavailable) printf 'recorded launch scope cannot be requested on this host' ;;
    process-evidence-unavailable) printf 'process evidence is unavailable' ;;
    clock-out-failed) printf 'terminal clock-out failed without releasing the shift' ;;
    install-pending) printf 'plugin install missing — confirming on the next wake' ;;
    install-removed) printf 'watchman stood down — no current plugin install' ;;
    install-mismatch) printf 'watchman stood down — the hooks copy of the plugin cannot be used' ;;
    recovery-stuck) printf 'unattended revival is stuck — recorded scope cannot be restored' ;;
    idle-stuck) printf 'idle worker revival is stuck — two recoveries failed' ;;
    *) printf 'unknown watchman outcome' ;;
  esac
}

ns_record_reason() { # <nightshift-dir> <code> [detail]
  local dir="$1" code="$2" detail="${3:-}"
  [ -d "$dir" ] || return 1
  case "$code" in
    completed|owner-stop|owner-disarm|stale-pid|invalid-session|exhausted-retry|unknown-wedge|revived|stand-down|wrong-host|deadline|clean-session-end|esc-standby|silent-standby|non-resumable-session|unreadable-rules|fresh-fallback|unsupported-state|process-evidence-unavailable|clock-out-failed|recovery-scope-unavailable|api-error|usage-limit|idle-after-limit|install-pending|install-removed|install-mismatch|recovery-stuck|idle-stuck) ;;
    *) code="stand-down" ;;
  esac
  detail="$(printf '%s' "$detail" | tr -d '\000-\037' | sed 's/[[:space:]]*$//')"
  ns_layout_parent "$dir" watch-reason || return 1
  printf '%s\n%s\n' "$code" "$detail" >"$(ns_layout_path "$dir" watch-reason)"
}

ns_reason_code() { sed -n 1p "$(ns_layout_path "$1" watch-reason)" 2>/dev/null | tr -d '[:space:]'; }

# The shift log is the owner's record of what the runtime did. Append-only, one line per
# event, in the format the gate and the control helpers already write. Hooks do not load
# the control module, so this is the writer they share.
ns_shift_log() { # <nightshift-dir> <line>
  local log
  [ -d "$1" ] || return 0
  ns_layout_set log "$1" shift-log
  mkdir -p "${log%/*}" 2>/dev/null || :
  printf '%s · %s\n' "$(ns_local_now second)" "$2" >>"$log"
}

# Workspace schema. One integer in .nightshift/state-version is the authority, and it names the
# layout the state files sit in. This plugin writes version 2. A missing marker is legacy version
# 0, and version 1 is the flat layout before it; both stay operable in the paths they have, and
# only an explicit migrate-state moves them. Newer integers fail closed. Never rewrite or downgrade
# a future marker; never migrate from hooks, start, status, archive, or recovery.
NS_STATE_VERSION="$NS_LAYOUT_VERSION"

# ns_state_kind <workspace>
# Prints: absent | legacy | current | malformed | future. Legacy is any version below this one.
# Return: 0 operable (legacy or current) · 1 malformed · 2 future · 3 absent
# ns_state_layout_note <version> — how a workspace on an earlier layout keeps its files, for the
# messages that offer the move: versions 0 and 1 keep every state file at the top of .nightshift/,
# version 2 keeps the shift's own files beside the shared ones instead of in a run folder.
ns_state_layout_note() {
  case "$1" in
    0 | 1) printf 'keeps every state file at the top of .nightshift/' ;;
    *) printf "keeps the shift's own files beside the shared ones, not in a run folder" ;;
  esac
}

ns_state_kind() {
  local ws="$1" ns marker raw lines
  ns="$ws/.nightshift"
  if [ ! -d "$ns" ]; then
    printf 'absent'
    return 3
  fi
  ns_layout_set marker "$ns" state-version
  if [ ! -e "$marker" ] && [ ! -L "$marker" ]; then
    printf 'legacy'
    return 0
  fi
  if [ -L "$marker" ] || [ ! -f "$marker" ]; then
    printf 'malformed'
    return 1
  fi
  IFS= read -r raw <"$marker" || true
  raw="$(printf '%s' "$raw" | tr -d '\r')"
  lines="$(awk 'END { print NR + 0 }' "$marker" 2>/dev/null)"
  case "$raw" in
    '' | *[!0-9]*)
      printf 'malformed'
      return 1
      ;;
    0) ;;
    0*)
      printf 'malformed'
      return 1
      ;;
  esac
  if [ "${#raw}" -gt 8 ] || [ "$lines" -gt 1 ]; then
    printf 'malformed'
    return 1
  fi
  if [ "$raw" -gt "$NS_STATE_VERSION" ]; then
    printf 'future'
    return 2
  fi
  if [ "$raw" -eq "$NS_STATE_VERSION" ]; then
    printf 'current'
    return 0
  fi
  printf 'legacy'
  return 0
}

# ns_state_version <workspace>
# Prints the integer when it can be read (0 if the marker is missing). Empty on
# absent or malformed. Return matches ns_state_kind.
ns_state_version() {
  local ws="$1" kind raw="" marker
  kind="$(ns_state_kind "$ws")"
  ns_layout_set marker "$ws/.nightshift" state-version
  case "$kind" in
    absent)
      return 3
      ;;
    legacy)
      if [ -f "$marker" ]; then
        IFS= read -r raw <"$marker" || true
        raw="$(printf '%s' "$raw" | tr -d '\r')"
      fi
      printf '%s' "${raw:-0}"
      return 0
      ;;
    current)
      printf '%s' "$NS_STATE_VERSION"
      return 0
      ;;
    future)
      IFS= read -r raw <"$marker" || true
      raw="$(printf '%s' "$raw" | tr -d '\r')"
      printf '%s' "$raw"
      return 2
      ;;
    *)
      return 1
      ;;
  esac
}

# ns_state_refuse_message <kind> — hook and skill diagnostic; no paths, no guesses.
ns_state_refuse_message() {
  case "$1" in
    future)
      printf 'Nightshift state-version is newer than this plugin supports (supported: %s). Upgrade Nightshift; never rewrite or downgrade the marker.' "$NS_STATE_VERSION"
      ;;
    malformed)
      printf 'Nightshift state-version is malformed. Inspect it only while unarmed; never guess a version.'
      ;;
    *)
      printf 'Nightshift state-version is unsupported.'
      ;;
  esac
}

# ns_write_state_version <workspace> <integer>
# Atomic replace of the marker. Refuses a symlink destination. Touches no other file.
ns_write_state_version() {
  local ws="$1" n="$2" ns marker tmp
  ns="$ws/.nightshift"
  ns_layout_set marker "$ns" state-version
  case "$n" in
    '' | *[!0-9]* | 0?*) return 1 ;;
  esac
  [ -d "$ns" ] || return 1
  if [ -L "$marker" ]; then
    return 1
  fi
  tmp="${marker%/*}/.state-version.$$"
  printf '%s\n' "$n" >"$tmp" || { rm -f "$tmp"; return 1; }
  mv "$tmp" "$marker" || { rm -f "$tmp"; return 1; }
}

# Retention — archive-only, preview-first. 0 means keep forever. Unreadable rules
# also mean 0: a broken file must never become a delete. Hooks, start, status,
# Doctor, and recovery must not call these apply helpers.

# ns_retention_days <workspace> <runtimeLogDays|archiveDays>
# Prints a non-negative integer. Missing, nested, or unreadable → 0.
ns_retention_days() {
  local ws="$1" key="$2" f raw=""
  ns_layout_set f "$ws/.nightshift" rules
  case "$key" in
    runtimeLogDays)
      [ -z "${NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS:-}" ] || { printf '%s' "$NIGHTSHIFT_RETENTION_RUNTIME_LOG_DAYS"; return 0; }
      ;;
    archiveDays)
      [ -z "${NIGHTSHIFT_RETENTION_ARCHIVE_DAYS:-}" ] || { printf '%s' "$NIGHTSHIFT_RETENTION_ARCHIVE_DAYS"; return 0; }
      ;;
    *)
      printf '0'
      return 0
      ;;
  esac
  if [ -f "$f" ]; then
    ns_rules_load "$f" && raw="$(_ns_rules_row retention "$key" "")" && {
      raw="${raw#*"$_NS_RULES_TAB"}"
    } || raw=0
  fi
  case "$raw" in
    '' | *[!0-9]*) printf '0' ;;
    *) printf '%s' "$raw" ;;
  esac
}

# True when an archive folder still holds open punch-list work or an armed marker. A folder a shift
# claimed holds a copy of its list as it ended, whose open items stayed live; only a page filed by
# an older version, without that claim, can hold work nothing else has.
ns_archive_has_open_work() {
  local dir="$1" f
  [ -d "$dir" ] || return 1
  [ ! -e "$dir/.shift-armed" ] || return 0
  [ ! -L "$dir/.shift-armed" ] || return 0
  { [ -f "$dir/.shift-id" ] && [ ! -L "$dir/.shift-id" ]; } && return 1
  for f in "$dir"/*; do
    if [ ! -f "$f" ] || [ -L "$f" ]; then
      continue
    fi
    case "${f##*/}" in
      punch-list.md | shipped.md)
        [ "$(ns_open_boxes "$f")" -eq 0 ] || return 0
        ;;
    esac
  done
  return 1
}

# ns_retention_eligible <workspace>
# Print "kind<TAB>rel<TAB>age<TAB>days" for allowlisted, old-enough, unprotected targets.
ns_retention_eligible() {
  local ws="$1" ns log_days arch_days age path rel log_rel archive
  ns="$ws/.nightshift"
  [ -d "$ns" ] || return 0
  log_days="$(ns_retention_days "$ws" runtimeLogDays)"
  arch_days="$(ns_retention_days "$ws" archiveDays)"
  ns_layout_rel_set log_rel "$ns" scheduled-log

  if [ "$log_days" -gt 0 ] && [ -e "$ns/$log_rel" ]; then
    path="$(ns_under_nightshift "$ws" "$log_rel")" && {
      age="$(ns_age_days "$path")" || age=""
      if [ -n "$age" ] && [ "$age" -ge "$log_days" ]; then
        printf '%s\t%s\t%s\t%s\n' runtime-log "$log_rel" "$age" "$log_days"
      fi
    }
  fi

  [ "$arch_days" -gt 0 ] || return 0
  archive="$(ns_archive_root "$ws")" || return 0
  archive="${archive#"$ns/"}"
  [ -d "$ns/$archive" ] || return 0
  for rel in "$ns/$archive"/*; do
    [ -e "$rel" ] || continue
    rel="${rel#"$ns/"}"
    # The retention list uses tabs between fields and newlines between records.
    case "$rel" in *[[:cntrl:]]*) continue ;; esac
    # A dated folder, the same with a shift number or a name after the date, or any folder a shift
    # claimed, as the name layout files one.
    case "$rel" in
      "$archive"/[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) ;;
      "$archive"/[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]-shift-[1-9]*)
        case "${rel##*-shift-}" in *[!0-9]*) continue ;; esac
        ;;
      *)
        { [ -f "$ns/$rel/.shift-id" ] && [ ! -L "$ns/$rel/.shift-id" ]; } || continue
        ;;
    esac
    if [ ! -d "$ns/$rel" ] || [ -L "$ns/$rel" ]; then
      continue
    fi
    path="$(ns_under_nightshift "$ws" "$rel")" || continue
    ns_archive_has_open_work "$path" && continue
    age="$(ns_age_days "$path")" || continue
    [ "$age" -ge "$arch_days" ] || continue
    printf '%s\t%s\t%s\t%s\n' archive "$rel" "$age" "$arch_days"
  done
}

# ns_armed_run <state-dir> — prints the first run whose armed marker is present (`workspace` in a
# layout without runs) and returns 0; 1 when nothing is armed. Retention reads every run, not only
# the selected one: the archive and the runtime log are shared by all of them.
ns_armed_run() {
  local ns="$1" v rel r dir
  ns_layout_version_set v "$ns"
  ns_layout_rel_at rel "$v" armed || return 1
  case "$rel" in
    'runs/*/'*)
      while IFS= read -r r; do
        [ -n "$r" ] || continue
        dir="$(ns_layout_run_dir "$ns" "$r")" || continue
        if [ -f "$ns/$dir/${rel#runs/\*/}" ]; then
          printf '%s\n' "$r"
          return 0
        fi
      done <<RUNS
$(ns_layout_runs "$ns")
RUNS
      return 1
      ;;
  esac
  [ -f "$ns/$rel" ] || return 1
  printf 'workspace\n'
}

# ns_retention_apply <workspace> — delete currently eligible allowlisted targets.
# Return: 0 deleted or nothing eligible · 1 armed · 2 refused/failed
ns_retention_apply() {
  local ws="$1" ns kind rel path
  ns="$ws/.nightshift"
  [ -d "$ns" ] || return 2
  if ns_armed_run "$ns" >/dev/null; then
    return 1
  fi
  while IFS="$(printf '\t')" read -r kind rel _ _; do
    [ -n "$rel" ] || continue
    path="$(ns_under_nightshift "$ws" "$rel")" || return 2
    case "$kind" in
      runtime-log)
        [ -f "$path" ] && [ ! -L "$path" ] || return 2
        rm -f "$path" || return 2
        ;;
      archive)
        [ -d "$path" ] && [ ! -L "$path" ] || return 2
        ns_archive_has_open_work "$path" && return 2
        rm -rf "$path" || return 2
        ;;
      *)
        return 2
        ;;
    esac
  done <<EOF
$(ns_retention_eligible "$ws")
EOF
}

# Artifact completion receipts live in .nightshift/receipts/. They replace a work-target
# git commit only while work-mode is artifact. Repository mode still requires a real commit.

# Real receipts directory only. A symlink here would let count, latest, and
# fingerprint follow files outside .nightshift/.
ns_receipts_usable_dir() {
  local dir
  dir="$(ns_receipts_dir "$1")"
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 1
  printf '%s' "$dir"
}

ns_receipts_count() {
  local dir n
  dir="$(ns_receipts_usable_dir "$1")" || {
    printf '0'
    return 0
  }
  n="$(find "$dir" -maxdepth 1 -type f ! -name '.*' 2>/dev/null | wc -l | tr -d ' ')"
  printf '%s' "${n:-0}"
}

# Newest completion receipt path, or status 1 when none exist.
# Primary key is mtime. Same-second uniqueness suffixes (`stamp-slug-n.md`)
# sort before `stamp-slug.md` in C locale (`-` < `.`), so a name-only sort
# can name the first write as latest. Tie-break maps `.md` → `-0.md` so the
# unsuffixed sibling sorts first and `-n` wins.
# The sort-row helper stays outside $(...) — a `case` `)` would close the substitution.
ns_latest_receipt_sort_row() {
  local path="$1" m key
  m="$(ns_mtime "$path")" || return 0
  case "$m" in
    '' | *[!0-9]*) return 0 ;;
  esac
  case "$path" in
    *.md) key="${path%.md}-0.md" ;;
    *) key="$path" ;;
  esac
  printf '%020d\t%s\t%s\n' "$m" "$key" "$path"
}

ns_latest_receipt() {
  local dir out tab
  dir="$(ns_receipts_usable_dir "$1")" || return 1
  out="$(
    find "$dir" -maxdepth 1 -type f ! -name '.*' -print 2>/dev/null | while IFS= read -r path; do
      [ -n "$path" ] || continue
      ns_latest_receipt_sort_row "$path"
    done | LC_ALL=C sort | tail -n 1
  )"
  [ -n "$out" ] || return 1
  tab="$(printf '\t')"
  printf '%s' "${out##*"$tab"}"
}


# ---------------------------------------------------------------------------------------------
# Reading one item out of the punch list, and holding the contract to what it was
#
# The bounded rule the gate and Status already use: a top-level checkbox line owns the indented
# lines that follow it, up to the next top-level line. Fenced code and nested lists inside an item
# are indented, so they belong to it and come through whole. This is not a Markdown parser and is
# not trying to be one.

# ns_punch_gates <punch-list> — the gates block verbatim, heading included, or nothing.
# The owner may change it mid-shift by design, so it is never digested and always reprinted.
ns_punch_gates() {
  awk -f "$NS_STATE_LIB/state-punch-gates.awk" "$1" 2>/dev/null
}

# ns_punch_gate_commands <punch-list> — the gates block's commands, one per line, from its
# ``- `command` `` bullets in the order written.
ns_punch_gate_commands() {
  local tick='`'
  ns_punch_gates "$1" | sed -n "s/^[[:space:]]*- ${tick}\(.*\)${tick}[[:space:]]*\$/\1/p"
}

# ns_punch_items <punch-list> — the lines under `## Items`, stopping at the next top-level heading.
#
# Not ns_items_section, which runs to the end of the file: that is the right boundary for counting
# boxes and the wrong one for a digest, because it would put a `## Notes` section the owner is free
# to edit inside the thing the gate holds still.
ns_punch_items() {
  awk -f "$NS_STATE_LIB/state-punch-items.awk" "$1" 2>/dev/null
}

# ns_punch_item <punch-list> <item> — one item with its sub-bullets, exactly as written. The item is
# named by its whole label, its number (`5`, `P03`), or its id; empty means the first still-open
# one. The first item that matches wins. Prints nothing when there is no such item.
ns_punch_item() {
  ns_punch_items "$1" | awk -v want="$2" -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-punch-item.awk"
}

# ns_punch_contract <punch-list> — everything above `## Items` except the gates block: the shift
# contract the owner wrote and nobody may edit while a shift is armed.
#
# The gates block is excluded from this digest and from the items one. It sits above `## Items` in
# the file, but the owner is meant to be able to change it mid-shift — tightening a gate after a
# near miss, relaxing one that is costing more than it catches — and `gatesDigest` already tracks
# it on its own terms.
ns_punch_contract() {
  awk -f "$NS_STATE_LIB/state-punch-contract.awk" "$1" 2>/dev/null
}

# ns_contract_allows_helpers <punch-list> — status 0 when the contract, outside HTML comments, names
# helpers: the owner's line allowing them, such as "use at most one helper". How many is the
# coordinator's to read from that line.
ns_contract_allows_helpers() {
  ns_punch_contract "$1" | awk '/<!--/ { c = 1 } !c && tolower($0) ~ /helper/ { f = 1 } /-->/ { c = 0 } END { exit !f }'
}

# ns_punch_items_normalised <punch-list> — every item line and sub-bullet with the checkbox state
# flattened, so ticking a box changes nothing and any other edit — a reworded item, a deleted one,
# an inserted one — changes everything. Closing an item as stopped is the other permitted move: its
# `[-]` is flattened like a tick, and the `Stopped:` sub-bullet it adds is left out.
#
# Line endings are flattened with it, here and in the contract. A shift can be handed from a macOS
# host to a Windows one, and a checkout that converts on the way would otherwise present a contract
# nobody touched as tampered with. The digest is a property of what the list says, not of how the
# filesystem it is sitting on ends a line.
ns_punch_items_normalised() {
  ns_punch_items "$1" | sed -e 's/^- \[[xX-]\]/- [ ]/' -e '/^[[:space:]][[:space:]]*-[[:space:]][[:space:]]*Stopped:/d'
}

# ns_punch_digest — a stable digest of stdin, from whatever the machine has. Same shape as every
# other digest Nightshift records: 64 lowercase hex characters.
ns_punch_digest() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 2>/dev/null | cut -d' ' -f1
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum 2>/dev/null | cut -d' ' -f1
  else
    return 1
  fi
}

# ns_punch_contract_digest <punch-list> / ns_punch_items_digest <punch-list>
ns_punch_contract_digest() { ns_punch_contract "$1" | ns_punch_digest; }
ns_punch_items_digest() { ns_punch_items_normalised "$1" | ns_punch_digest; }

# ns_punch_list_view <punch-list> — the list as the clock-out gate records it, so a later reading
# can name what moved: `contract<TAB><digest>`, then one line per item,
# `item<TAB><key><TAB><label><TAB><text>`. The key is the item's id, or its label when it has none;
# the text is the item and its sub-bullets as ns_punch_items_normalised has them, lines joined by a
# unit separator and without the blank lines that trail it, so a tick, or the item after it going
# away, changes nothing.
ns_punch_list_view() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  printf 'contract\t%s\n' "$(ns_punch_contract_digest "$1")"
  ns_punch_items_normalised "$1" | awk -f "$NS_STATE_ITEM_AWK" -f "$NS_STATE_LIB/state-punch-list-view.awk"
}

# ns_punch_list_changes <earlier-view-file> <later-view-file> — what moved between two views, one
# change per line: `contract`, `added<TAB><label>`, `removed<TAB><label>` or
# `reworded<TAB><label>`, items in the later list's order, then the removed ones. An item is the
# same item by its key, or by its label when its id was added or dropped. Nothing when the two lists
# say the same.
ns_punch_list_changes() {
  awk -F '\t' -f "$NS_STATE_LIB/state-punch-list-changes.awk" "$1" "$2"
}

# ns_punch_list_note <nightshift-dir> <punch-list> — the history of the list during a shift. The
# list is compared with the view last recorded in `list-seen`; every change is named in one
# shift-log line (`punch list changed: added "…"; reworded "…"; …`), and the list as it is now
# becomes the recorded view. Nothing is refused: the owner reads how the list moved and judges it.
# With no view recorded yet the list is recorded and nothing is logged. Status 0 when something
# moved, 1 otherwise.
ns_punch_list_note() {
  local ns="$1" list="$2" seen now changes kind label summary=""
  ns_layout_set seen "$ns" list-seen 2>/dev/null || return 1
  [ ! -L "$seen" ] || return 1
  if [ ! -f "$list" ] || [ -L "$list" ]; then
    [ -f "$seen" ] || return 1
    rm -f "$seen"
    ns_shift_log "$ns" "punch list changed: the punch list is gone"
    return 0
  fi
  now="$seen.$$"
  mkdir -p "${seen%/*}" 2>/dev/null
  ns_punch_list_view "$list" >"$now" 2>/dev/null || { rm -f "$now"; return 1; }
  changes=""
  [ ! -f "$seen" ] || changes="$(ns_punch_list_changes "$seen" "$now")"
  mv -f "$now" "$seen" || { rm -f "$now"; return 1; }
  [ -n "$changes" ] || return 1
  while IFS="$(printf '\t')" read -r kind label; do
    case "$kind" in
      contract) summary="${summary:+$summary; }the contract above ## Items changed" ;;
      added | removed | reworded) summary="${summary:+$summary; }$kind \"$label\"" ;;
    esac
  done <<EOF
$changes
EOF
  ns_shift_log "$ns" "punch list changed: $summary"
  return 0
}

# ---------------------------------------------------------------- preflight explanations
#
# The explanation belongs on the verdict line that occurred, not in a paragraph the model reads on
# every Start for verdicts that did not. It is printed here from lib/preflight-explain.txt, which
# the PowerShell twin reads too: one copy of the text, so the two hosts cannot word the same
# verdict differently.

# ns_explain_lines <kind> <topic> — the records of that kind for that topic, in file order.
# Prints nothing when the topic has none, which is not an error: a topic without a record keeps
# its verdict and its own repairs.
ns_explain_lines() {
  local file
  file="${NS_EXPLAIN_FILE:-}"
  [ -n "$file" ] || return 0
  [ -f "$file" ] || return 0
  awk -F '\t' -v kind="$1" -v topic="$2" -f "$NS_STATE_LIB/state-explain-lines.awk" "$file" 2>/dev/null
}

# ns_explain_emit <topic> — the explanation for a topic, then any repairs the table carries for it.
# Called by the warn and refuse emitters, so no verdict site has to remember to do it.
ns_explain_emit() {
  ns_explain_lines explain "$1" | while IFS= read -r line; do
    [ -n "$line" ] && printf 'explain %s %s\n' "$1" "$line"
  done
  ns_explain_lines repair "$1" | while IFS= read -r line; do
    [ -n "$line" ] && printf 'repair %s\n' "$line"
  done
}

# ns_explain_topic <verdict text> — the first word, which every verdict leads with.
ns_explain_topic() {
  case "$1" in
    *' '*) printf '%s' "${1%% *}" ;;
    *) printf '%s' "$1" ;;
  esac
}

# ---------------------------------------------------------------- the facts Status renders
#
# Counting is mechanics — the boxes below a heading, drafting-table boxes only after the first
# rule, the deadline against the clock, the stall counter. The skill renders; these produce, so
# none of it is derived by hand.
#
# Bounded readers, never Markdown parsers: each one takes the first line of an entry under the
# shape the file already has, so a file the owner has written prose into still yields facts rather
# than a guess.

# ns_status_open_title <punch-list> — the title line of the first still-open item, without its
# checkbox or bold markers. Empty when nothing is open.
ns_status_open_title() {
  ns_punch_item "$1" "" 2>/dev/null | awk -f "$NS_STATE_LIB/state-status-open-title.awk"
}

# ns_status_entry_titles <file> <max> — the first line of each top-level `- ` entry, trimmed.
# Used for the parking lot and the snag log, which share that shape.
ns_status_entry_titles() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  awk -v max="${2:-0}" -f "$NS_STATE_LIB/state-status-entry-titles.awk" "$1" 2>/dev/null
}

# ns_status_entry_count <file> — how many such entries the file holds.
ns_status_entry_count() {
  if ! { [ -f "$1" ] && [ ! -L "$1" ]; }; then printf '0'; return 0; fi
  awk '/^Filed:/ { next } /^- Filed:/ { next } /^- / { n++ } END { printf "%d", n + 0 }' "$1" 2>/dev/null || printf '0'
}

# ns_status_opportunity_counts <opportunity-map> — `candidate=N building=N shipped=N rejected=N
# parked=N` from the `Status:` lines the map already carries.
ns_status_opportunity_counts() {
  if ! { [ -f "$1" ] && [ ! -L "$1" ]; }; then printf 'candidate=0 building=0 shipped=0 rejected=0 parked=0'; return 0; fi
  awk -f "$NS_STATE_LIB/state-status-opportunity-counts.awk" "$1" 2>/dev/null || printf 'candidate=0 building=0 shipped=0 rejected=0 parked=0'
}

# ns_status_building <opportunity-map> — the building entry's title, then its `Phase:`, `Next:` and
# `Verify remaining:` lines, one per line. Nothing when none is building.
#
# An entry runs from a heading to the next heading. More than one building entry is inconsistent
# state the model reports without changing; this prints the first, and the count says there is more.
ns_status_building() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  awk -f "$NS_STATE_LIB/state-status-building.awk" "$1" 2>/dev/null
}

# ns_status_stop_reason <ns> — the first line of the stop-work marker, or nothing.
ns_status_stop_reason() {
  local ns_marker
  ns_layout_set ns_marker "$1" stop
  [ -f "$ns_marker" ] && [ ! -L "$ns_marker" ] || return 0
  ns_line=""
  IFS= read -r ns_line <"$ns_marker" 2>/dev/null || [ -n "$ns_line" ] || return 0
  printf '%s' "${ns_line%$'\r'}"
}

# ns_status_transitions <shift-log> <max> — the journal lines that record a shift changing hands:
# a stand-down, a revival, a host change. Compacted to their first sentence.
ns_status_transitions() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 0
  awk -v max="${2:-3}" -f "$NS_STATE_LIB/state-status-transitions.awk" "$1" 2>/dev/null
}

# ns_status_run_state <ns> — state of the selected run.
ns_status_run_state() {
  local ended stop armed
  ns_layout_set ended "$1" ended
  ns_layout_set stop "$1" stop
  ns_layout_set armed "$1" armed
  if [ -f "$stop" ] && [ ! -L "$stop" ]; then printf 'stopped'
  elif [ -f "$ended" ] && [ ! -L "$ended" ]; then printf 'ended'
  elif [ -f "$armed" ]; then printf 'armed'
  else printf 'not armed'
  fi
}

# ns_status_run_summary <ns> <run> — the run's state, open item and deadline.
ns_status_run_summary() {
  local run="$2" state punch title deadline
  state="$(NIGHTSHIFT_RUN="$run" ns_status_run_state "$1")"
  NIGHTSHIFT_RUN="$run" ns_layout_set punch "$1" punch-list
  title="$(ns_status_open_title "$punch")"
  deadline="$(NIGHTSHIFT_RUN="$run" ns_status_deadline_remaining "$1")"
  printf '%s, open item %s, deadline %s' "$state" "${title:-none}" "${deadline:-none (finite list)}"
}

# ns_status_deadline_remaining <ns> — `<n>h<m>m remaining`, `passed`, or nothing when there is no
# deadline. The clock is read once, here, rather than in the skill.
ns_status_deadline_remaining() {
  local ns_file
  ns_layout_set ns_file "$1" deadline
  [ -f "$ns_file" ] && [ ! -L "$ns_file" ] || return 0
  ns_epoch=""
  IFS= read -r ns_epoch <"$ns_file" 2>/dev/null || [ -n "$ns_epoch" ] || return 0
  ns_epoch="${ns_epoch%$'\r'}"
  case "$ns_epoch" in '' | *[!0-9]*) return 0 ;; esac
  ns_now="$(date +%s 2>/dev/null)" || return 0
  if [ "$ns_epoch" -le "$ns_now" ]; then
    printf 'passed'
    return 0
  fi
  ns_left=$((ns_epoch - ns_now))
  printf '%dh%02dm remaining' "$((ns_left / 3600))" "$(((ns_left % 3600) / 60))"
}
