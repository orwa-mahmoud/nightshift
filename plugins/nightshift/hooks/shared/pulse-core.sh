#!/usr/bin/env bash
# pulse-core.sh — what the pulse hook does, for every host: the overwrite-only writer for
# .nightshift/run/.shift-pulse, the usage reading, the item marks and the notices.
#
# hooks/pulse.sh parses the payload, then calls these with the bound session id. One line:
# epoch<space>session-id. Identity check, not the lease: helpers never write; Cursor's origin IDE
# stops writing once a recorded CLI worker has run. Inert outside an active shift (same as
# session-end). Silent stdout.

ns_pulse_owner_ok() { # <ns> <sid>
  local rec worker
  [ -n "${2:-}" ] || return 1
  worker="$(ns_cursor_worker_id "$1")"
  if [ -n "$worker" ]; then
    [ "$2" = "$worker" ] && return 0
    ns_cursor_worker_ran "$1" && return 1
  fi
  rec="$(ns_session_line "$1" 1)"
  [ -n "$rec" ] && [ "$2" = "$rec" ]
}

ns_pulse_emit() { # <ns> <sid>
  local ns="$1" sid="$2" punch armed ended pulse epoch open
  [ -n "$ns" ] && [ -n "$sid" ] || return 0
  ns_layout_set punch "$ns" punch-list
  ns_layout_set armed "$ns" armed
  ns_layout_set ended "$ns" ended
  if [ ! -f "$armed" ] || [ ! -f "$punch" ] \
    || { [ -f "$ended" ] && [ ! -L "$ended" ]; }; then
    return 0
  fi
  # A failed count is not zero. The session is alive either way, so the pulse stands.
  open="$(ns_open_boxes "$punch")" || open=1
  [ "$open" -gt 0 ] || return 0
  ns_pulse_owner_ok "$ns" "$sid" || return 0
  epoch="$(date +%s)"
  ns_layout_set pulse "$ns" pulse
  [ -L "$pulse" ] && rm -f "$pulse"
  printf '%s %s\n' "$epoch" "$sid" >"$pulse"
  return 0
}


# ns_pulse_usage <ns> <host> <sid> <transcript-or-payload> — take one reading, if the owner wants
# usage measured and this session owns the shift.
#
# The pulse already fires on every tool call on all three hosts, so the reading rides on something
# that was going to happen anyway: no daemon, no timer, no polling, no second session. On Claude it
# advances the transcript offset and reads only the appended bytes; on Codex it tails the rollout's
# running total; on Cursor there is no transcript and the figures arrive on the payload itself.
#
# Silent, and never fatal: a host that reports nothing leaves no snapshot, and the report says
# `unavailable` rather than zero.
ns_pulse_usage() {
  local ns="$1" host="$2" sid="$3" src="$4" armed
  [ -n "$ns" ] && [ -n "$src" ] || return 0
  ns_layout_set armed "$ns" armed
  [ -f "$armed" ] || return 0
  [ ! -e "$(ns_layout_path "$ns" stop)" ] || return 0
  ns_pulse_owner_ok "$ns" "$sid" || return 0
  ns_receipts_enabled "${ns%/.nightshift}" || return 0
  [ "$(ns_receipts "${ns%/.nightshift}" usage)" != off ] || return 0
  # How the reading is taken, and where the shift's own start is stood up, is the host's.
  ns_host_call "$host" host_usage_read "$ns" "$sid" "$src" || :
  return 0
}

# ns_pulse_turn <ns> <turn-identity> <turn-fields> — record which items this Cursor turn covered: the
# items ticked inside it, whose sessions closed before its reading arrived, and the item still being
# worked. The closed sessions take the reading now; the open one takes it when it closes.
ns_pulse_turn() {
  local ns="$1" project="${1%/.nightshift}" ticks active covered="" label nr entry generation model="${4:-}"
  case "$model" in
    *[!A-Za-z0-9._:+-]*) model="" ;;
  esac
  ticks="$(ns_usage_cursor_turn "$ns" "$2")"
  while IFS=$'\t' read -r label nr; do
    [ -n "$label" ] || continue
    covered="$covered${covered:+;}$(ns_usage_turn_enc "$label")@$nr"
  done <<<"$ticks"
  active="$(ns_usage_active "$ns")"
  if [ -n "$active" ] && ! printf '%s\n' "$ticks" | cut -f1 | grep -qxF -- "$active"; then
    covered="$covered${covered:+;}$(ns_usage_turn_enc "$active")@open"
  fi
  ns_usage_turn_note "$ns" "$2" "$3" "$covered" || return 0
  covered="$(ns_usage_turn_covered "$ns" "$2")"
  generation="$(ns_usage_generation "$ns" "$(ns_policy_shift_id "$project" 2>/dev/null)")"
  label=""
  while IFS= read -r entry; do
    nr="${entry##*@}"
    case "$nr" in '' | *[!0-9]*) continue ;; esac
    label="$(ns_usage_turn_dec "${entry%@*}")"
    ns_receipt_set_turns "$(ns_receipt_path "$project" "$label")" "$label" "$generation:$nr" \
      "$(ns_usage_turns_for "$ns" "$label" "$nr")" "$model" || :
  done < <(printf '%s\n' "$covered" | tr ';' '\n')
  [ -z "$label" ] || ns_receipts_write_index "$project" || :
}

# ns_usage_carry <nightshift-dir> <id> — the last response identity counted for this transcript.
#
# Handed back to the reader so a response whose lines straddle two reads is counted once. Empty for
# a transcript never read, which is right: there is no half-read response to skip.
ns_usage_carry() {
  local file line
  file="$(ns_usage_dir "$1")/segments.tsv"
  [ -f "$file" ] || return 0
  while IFS= read -r line; do
    case "$line" in
      "$2	"*)
        printf '%s' "$line" | cut -f8
        return 0
        ;;
    esac
  done <"$file"
  return 0
}

# ns_usage_offset <ns> <transcript> — the byte offset this transcript was last read to.
ns_usage_offset() {
  local file line
  file="$(ns_usage_dir "$1")/segments.tsv"
  [ -f "$file" ] || { printf '0'; return 0; }
  while IFS= read -r line; do
    case "$line" in
      "$2	"*)
        printf '%s' "$line" | cut -f5
        return 0
        ;;
    esac
  done <"$file"
  printf '0'
}

# ns_pulse_receipts_enabled <project> — status 0 unless the owner turned receipts off.
ns_pulse_receipts_enabled() {
  [ "$(ns_receipts "$1" enabled)" != false ]
}

# ns_pulse_receipts_basename <project> <label> — the file stem the notice names.
ns_pulse_receipts_basename() {
  ns_receipt_base "$1" "$2"
}

# ns_pulse_receipts_sections <project> <label> — the approach clause on an item-start notice. An
# item that asks for evidence, or a shift that asks it of every item, gets an Evidence section and
# the folder its large files go in.
ns_pulse_receipts_sections() {
  local path folder="" shift_default=""
  if ns_item_evidence_asked "$(ns_layout_path "$1/.nightshift" punch-list)" "$2"; then
    folder="$(ns_layout_name "$1/.nightshift" receipts)/$(ns_pulse_receipts_basename "$1" "$2")/"
  else
    shift_default="$(ns_receipts "$1" evidence.default 2>/dev/null)" || shift_default=""
    [ -z "$shift_default" ] ||
      folder="$(ns_layout_name "$1/.nightshift" receipts)/$(ns_pulse_receipts_basename "$1" "$2")/"
  fi
  path="$(ns_receipts "$1" templatePath 2>/dev/null)" || path=""
  if [ -n "$path" ]; then
    printf 'follow the owner'\''s template at %s' "$path"
    [ -n "$folder" ] || return 0
    printf ', linking the evidence wherever that template puts it'
  elif [ -n "$folder" ]; then
    printf 'sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Evidence · Check it yourself · Outputs · Parked decisions and snags'
  else
    printf 'sections: What was delivered · Why · Tried and rejected · Verification · Not verified · Check it yourself · Outputs · Parked decisions and snags.'
    return 0
  fi
  [ -z "$shift_default" ] || printf '; the shift asks every item for this evidence: %s' "$shift_default"
  printf '; short evidence inline, large files in %s linked relatively, and evidence that could not be produced written as %s.' \
    "$folder" "\`unavailable — <reason>\`"
}

# ns_pulse_database_notice <project> — the item-start notice's database step, while the receipts
# follow the shipped template; an owner's template decides its own sections.
ns_pulse_database_notice() {
  local path
  path="$(ns_receipts "$1" templatePath 2>/dev/null)" || path=""
  [ -z "$path" ] || return 0
  printf 'if this item changes a database, write database.md in its receipt folder under %s and add a Database changes section after Verification, as the database-changes guide of the nightshift skill says; Nightshift draws the diagrams from that file' \
    "$(ns_layout_name "$1/.nightshift" receipts)"
}

# ns_pulse_receipts_start_line <project> <label> — with the architecture diagram on, the notice also
# carries the step the item owes it, and with the shipped template the database step.
ns_pulse_receipts_start_line() {
  local sections diagram database order
  sections="$(ns_pulse_receipts_sections "$1" "$2")"
  diagram="$(ns_architecture_notice "$1")"
  [ -z "$diagram" ] || sections="${sections%.}; $diagram."
  database="$(ns_pulse_database_notice "$1")"
  [ -z "$database" ] || sections="${sections%.}; $database."
  # A coordinator whose contract allows helpers hears it at every item; a helper never hands out.
  if ns_contract_allows_helpers "$(ns_layout_path "$1/.nightshift" punch-list)" &&
    ! ns_layout_helper_field "$1/.nightshift" "${NIGHTSHIFT_RUN-}" parent >/dev/null; then
    sections="${sections%.}; the contract allows helpers: before you start it, hand any open item that touches other files and needs nothing from this one to a helper with \`ns start-helper --item <id> --host <host>\`, then merge, gate and tick it as the Helpers section of the nightshift skill says."
  fi
  order="$(ns_item_order_notice "$(ns_layout_path "$1/.nightshift" punch-list)" "$2")"
  [ -z "$order" ] || sections="${sections%.}; $order"
  printf 'receipts: item %s started — open %s/%s.md with one paragraph on the approach; %s' \
    "$2" "$(ns_layout_name "$1/.nightshift" receipts)" "$(ns_pulse_receipts_basename "$1" "$2")" \
    "$sections"
}

# ns_pulse_receipts_tick_line <project> <label>
ns_pulse_receipts_tick_line() {
  printf 'receipts: item %s is ticked — write its closing paragraph in %s/%s.md now, before starting the next item.' \
    "$2" "$(ns_layout_name "$1/.nightshift" receipts)" "$(ns_pulse_receipts_basename "$1" "$2")"
}

# ns_pulse_receipts_cadence_line <project> <label>
ns_pulse_receipts_cadence_line() {
  printf 'receipts: progress update due for %s — refresh the progress paragraph in %s/%s.md: where it stands, what is left.' \
    "$2" "$(ns_layout_name "$1/.nightshift" receipts)" "$(ns_pulse_receipts_basename "$1" "$2")"
}

# ns_pulse_ticked_labels <project> — every ticked item label, punch-list order, one per line.
ns_pulse_ticked_labels() {
  local punch
  ns_layout_set punch "$1/.nightshift" punch-list
  [ -f "$punch" ] || return 0
  ns_item_rows "$punch" ticked | cut -f1
}

# Previous-pulse facts live under usage/, never in the punch list.
ns_pulse_previous_file() { printf '%s/previous-pulse' "$(ns_usage_dir "$1")"; }
ns_pulse_previous_ticked_file() { printf '%s/previous-ticked' "$(ns_usage_dir "$1")"; }

ns_pulse_previous_get() { # <ns> <key>
  local file line
  file="$(ns_pulse_previous_file "$1")"
  [ -f "$file" ] && [ ! -L "$file" ] || return 1
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
      "$2	"*)
        printf '%s' "${line#*$'\t'}"
        return 0
        ;;
    esac
  done <"$file"
  return 1
}

ns_pulse_previous_write() { # <ns> <active> <ticked>
  local dir file
  dir="$(ns_usage_dir "$1")"
  mkdir -p "$dir" 2>/dev/null || return 0
  [ -L "$dir" ] && return 0
  file="$(ns_pulse_previous_file "$1")"
  [ -L "$file" ] && rm -f "$file"
  printf 'active\t%s\nticked\t%s\n' "$2" "$3" >"$file" 2>/dev/null || :
}

# ns_pulse_report_due <ns> <project> — the cadence line, or nothing.
#
# The notice is written to a marker before it is emitted, and cleared when the item's receipt
# file changes or the item is ticked. A marker that names a different item than the one now
# open is dropped. A revived session still finds the notice; it stands until the receipt changes,
# so a long pause is one overdue notice rather than one per minute that passed.
ns_pulse_report_due() {
  local ns="$1" project="$2" label due want armed marker
  ns_layout_set armed "$ns" armed
  ns_layout_set marker "$ns" receipt-due
  [ -f "$armed" ] || return 1
  ns_pulse_receipts_enabled "$project" || return 1
  label="$(ns_pulse_active_item "$project")" || return 1
  [ -n "$label" ] || return 1
  # With helpers on the open items, the one left over is not started until its receipt is.
  if [ ! -f "$(ns_receipt_path "$project" "$label")" ] &&
    [ -n "$(ns_run_held_items "$ns" "${NIGHTSHIFT_RUN-}")" ]; then
    return 1
  fi
  want="$(ns_pulse_receipts_cadence_line "$project" "$label")"
  if [ -f "$marker" ] && [ ! -L "$marker" ]; then
    due="$(cat "$marker" 2>/dev/null)" || due=""
    case "$due" in
      *"for ${label} —"*|*"for ${label}")
        # Refreshing the receipt is what answers the notice. The window notices the change and
        # drops the marker, so a refreshed receipt is not reminded again on the next call.
        ns_usage_window "$ns" "$label" "$(ns_receipt_path "$project" "$label")" >/dev/null || :
        if [ -f "$marker" ]; then
          printf '%s' "$due"
          return 0
        fi
        ;;
      *)
        # The marker names an item that is no longer the open one; it answers nothing now.
        rm -f "$marker" 2>/dev/null || :
        ;;
    esac
  fi
  ns_usage_progress_due "$project" "$label" || return 1
  printf '%s' "$want" >"$marker" 2>/dev/null || return 1
  printf '%s' "$want"
}

# ns_pulse_receipts_notice <ns> <project> — start, tick, and cadence lines for this pulse.
#
# Previous-pulse facts are read and rewritten here. Each line is injected once for a change;
# identical cadence text is not re-emitted after the item it names has been ticked.
ns_pulse_receipts_notice() {
  local ns="$1" project="$2" prev_active prev_ticked active ticked line first=1 due
  local labels_file usage now_file armed
  ns_layout_set armed "$ns" armed
  [ -f "$armed" ] || return 1
  ns_pulse_receipts_enabled "$project" || return 1
  prev_active="$(ns_pulse_previous_get "$ns" active 2>/dev/null)" || prev_active=""
  prev_ticked="$(ns_pulse_previous_get "$ns" ticked 2>/dev/null)" || prev_ticked="0"
  case "$prev_ticked" in '' | *[!0-9]*) prev_ticked=0 ;; esac
  active="$(ns_pulse_active_item "$project" 2>/dev/null)" || active=""
  ticked="$(ns_ticked_boxes "$(ns_layout_path "$ns" punch-list)" 2>/dev/null)" || ticked=0
  case "$ticked" in '' | *[!0-9]*) ticked=0 ;; esac
  labels_file="$(ns_pulse_previous_ticked_file "$ns")"
  ns_layout_set usage "$ns" usage
  now_file="$usage/.ticked-now"
  mkdir -p "$usage" 2>/dev/null || :
  : >"$now_file"
  ns_pulse_ticked_labels "$project" >"$now_file" 2>/dev/null || :
  if [ "$ticked" -gt "$prev_ticked" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
      [ -n "$line" ] || continue
      if [ -f "$labels_file" ] && [ ! -L "$labels_file" ]; then
        grep -Fqx -- "$line" "$labels_file" 2>/dev/null && continue
      fi
      if [ "$first" -eq 1 ]; then
        printf '%s' "$(ns_pulse_receipts_tick_line "$project" "$line")"
        first=0
      else
        printf '\n%s' "$(ns_pulse_receipts_tick_line "$project" "$line")"
      fi
    done <"$now_file"
  fi
  if [ -n "$active" ] && [ "$active" != "$prev_active" ]; then
    # An item carried from an earlier shift may have been renumbered or retitled since; its receipt
    # says so before the model opens it.
    ns_receipt_track_label "$(ns_receipt_path "$project" "$active")" "$active" || :
    if [ "$first" -eq 1 ]; then
      printf '%s' "$(ns_pulse_receipts_start_line "$project" "$active")"
      first=0
    else
      printf '\n%s' "$(ns_pulse_receipts_start_line "$project" "$active")"
    fi
  fi
  due="$(ns_pulse_report_due "$ns" "$project" 2>/dev/null)" || due=""
  if [ -n "$due" ]; then
    if [ "$first" -eq 1 ]; then
      printf '%s' "$due"
      first=0
    else
      printf '\n%s' "$due"
    fi
  fi
  ns_pulse_previous_write "$ns" "$active" "$ticked"
  if [ -L "$labels_file" ]; then
    rm -f "$labels_file"
  fi
  if [ -d "$usage" ] && [ ! -L "$usage" ]; then
    mv "$now_file" "$labels_file" 2>/dev/null || :
  fi
  [ "$first" -eq 0 ]
}

# ns_pulse_notices <ns> <project> — every notice this pulse has for the agent: the owner's new
# messages (ns_message_notice), each question the owner left unanswered for the whole wait
# (ns_ask_owner_notice), the receipt lines, then a budget the item being worked has just spent
# (ns_budget_check). Nothing when there is none.
ns_pulse_notices() {
  local receipts budget messages ask part out=""
  receipts="$(ns_pulse_receipts_notice "$1" "$2")" || receipts=""
  budget="$(ns_budget_check "$1" "$2")" || budget=""
  messages="$(ns_message_notice "$1")" || messages=""
  ask="$(ns_ask_owner_notice "$1" "$2")" || ask=""
  for part in "$messages" "$ask" "$receipts" "$budget"; do
    [ -n "$part" ] || continue
    out="${out:+$out
}$part"
  done
  printf '%s' "$out"
}

# ns_pulse_stop_notice <ns> <sid> <host> — the notice for a stop-work order standing on a shift that
# has not ended: start nothing new and clock out in order. Shown to the session that owns the shift
# and to a worker holding its lease (a background or revived worker), whose session record a stop
# drops. A headless worker meets no stop attempt until its list is done, so this notice is how a
# stop reaches it in time. Nothing for anyone else.
ns_pulse_stop_notice() {
  local ns="$1" sid="$2" host="$3" stop ended
  ns_layout_set stop "$ns" stop || return 0
  ns_layout_set ended "$ns" ended || return 0
  [ -f "$stop" ] && [ ! -L "$stop" ] || return 0
  if [ -f "$ended" ] && [ ! -L "$ended" ]; then return 0; fi
  ns_pulse_owner_ok "$ns" "$sid" ||
    ns_lease_nonce_matches "$ns" "$host" "${NIGHTSHIFT_LEASE_NONCE:-}" "${NIGHTSHIFT_LEASE_GENERATION:-}" ||
    return 0
  printf 'A stop-work order is in place for this shift. Start nothing new: commit the work in hand as a wip: commit (in artifact mode, mark the item'"'"'s receipt in progress), add one handover line to the shift log, and end your turn.'
}

# ns_pulse_notices_for <ns> <project> <sid> <host> — what this pulse tells this session: a standing
# stop-work order first, then, for the session that owns the shift, every other notice.
ns_pulse_notices_for() {
  local stop rest=""
  stop="$(ns_pulse_stop_notice "$1" "$3" "$4")"
  if ns_pulse_owner_ok "$1" "$3"; then rest="$(ns_pulse_notices "$1" "$2")"; fi
  if [ -n "$stop" ] && [ -n "$rest" ]; then
    printf '%s\n%s' "$stop" "$rest"
  else
    printf '%s%s' "$stop" "$rest"
  fi
}

# ns_pulse_active_item <project> — the item being worked; see ns_active_item.
ns_pulse_active_item() { ns_active_item "$1"; }

# ns_pulse_marks <ns> <project> — mark every item ticked since the last mark, at this moment.
#
# The gate marks on a stop attempt, so two items ticked between stops both get the reading taken at
# the stop: the first is billed everything since the previous mark and the second nothing. The pulse
# fires on the PostToolUse of the edit that ticked the box, so a mark taken here carries the reading
# at the moment the work finished.
#
# It calls the gate's own sync rather than a parallel loop. One code path writes the marks and the
# report lines, whichever side gets there first, and the gate stays as the catch-up for a pulse that
# never fired.
ns_pulse_marks() { # <ns> <project> <sid> [transcript]
  local ns="$1" project="$2" sid="$3" src="${4:-}" punch ticked core
  [ -d "$ns" ] || return 0
  # The same three conditions the reading itself needs: an armed shift, owned by this session, with
  # the report on. Anything else is a to-do list in a folder, and it is not billed.
  [ -f "$(ns_layout_path "$ns" armed)" ] || return 0
  ns_pulse_owner_ok "$ns" "$sid" || return 0
  ns_receipts_enabled "$project" || return 0
  ns_layout_set punch "$ns" punch-list
  [ -f "$punch" ] || return 0
  # gate-core.sh sits beside this file, whichever hook sourced it.
  core="${BASH_SOURCE[0]%/*}"
  [ "$core" != "${BASH_SOURCE[0]}" ] || core=.
  core="$core/gate-core.sh"
  if ! command -v ns_gate_usage_sync >/dev/null 2>&1; then
    [ -f "$core" ] || return 0
    # shellcheck source=plugins/nightshift/hooks/shared/gate-core.sh
    . "$core" || return 0
  fi
  ticked="$(ns_ticked_boxes "$punch" 2>/dev/null)" || return 0
  case "$ticked" in '' | *[!0-9]*) return 0 ;; esac
  # Marks are read-modify-write: two pulses deciding at once that the same box is unmarked would both
  # mark it, and the second mark closes an empty span. They are written under the site lock; a pulse
  # that cannot take it leaves the marks to the holder, and the gate catches up on its next stop.
  ns_lock "$ns" || return 0
  if [ -e "$(ns_layout_path "$ns" stop)" ]; then ns_unlock "$ns"; return 0; fi
  # A pause stays open until the next tool call after work resumes.
  if [ -f "$(ns_usage_dir "$ns")/pause-open" ]; then
    ns_usage_resume "$ns" || :
  fi
  ns_gate_usage_sync "$ns" "$project" "$punch" "$ticked" "$src" || :
  # Then follow the item being worked, so a stretch spent on one item is not charged to another.
  ns_gate_usage_switch "$ns" "$project" "$(ns_pulse_active_item "$project")"
  ns_unlock "$ns"
}
