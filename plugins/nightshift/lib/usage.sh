#!/usr/bin/env bash
# usage.sh — what a shift cost, read from the records the host already keeps.
#
# Nightshift does the per-item accounting; the model does none of it. On no host can a model see
# its own token usage from inside the conversation, so an instruction to measure it can only
# produce `unavailable`. The hosts do expose the numbers — to the hooks Nightshift already
# registers — and this is where those numbers are read.
#
# Everything here is a cumulative counter and a pair of marks. A snapshot is that counter at one
# moment, in the host's own field names; an item's cost is the difference between the snapshot at
# its start and the snapshot at its tick. No counter is ever reset: the delta is the reset.
#
# A snapshot line is one record, tab-separated:
#
#   <epoch>\t<host>\t<model>\t<source>\t<identity>\t<k=v,k=v,...>
#
# `identity` is the transcript path or payload identity the reading came from. When it changes —
# a revival after an outage, a fresh CLI worker, a model change, or a counter that went backwards —
# a new segment opens rather than a negative delta being taken across the seam.
#
# Nothing here reads a host's storage at large: only the transcript the hook was handed and the
# payload the host delivered. No network, no credentials, no tokenizer, no estimate.

# The programs this module runs sit beside it.
_ns_usage_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_usage_dir" != "${BASH_SOURCE[0]}" ] || _ns_usage_dir=.

# The awk half sits next to this file, resolved without dirname so a hostile PATH cannot reach it.
_NS_USAGE_CLAUDE_AWK="${BASH_SOURCE[0]%/*}"
[ "$_NS_USAGE_CLAUDE_AWK" != "${BASH_SOURCE[0]}" ] || _NS_USAGE_CLAUDE_AWK=.
_NS_USAGE_AWK_DIR="$_NS_USAGE_CLAUDE_AWK"
_NS_USAGE_CLAUDE_AWK="$_NS_USAGE_AWK_DIR/usage-claude.awk"
_NS_USAGE_CODEX_AWK="$_NS_USAGE_AWK_DIR/usage-codex.awk"
_NS_USAGE_CURSOR_AWK="$_NS_USAGE_AWK_DIR/usage-cursor.awk"
_NS_USAGE_CURSOR_STREAM_AWK="$_NS_USAGE_AWK_DIR/usage-cursor-stream.awk"
_NS_USAGE_PAUSES_AWK="$_NS_USAGE_AWK_DIR/usage-pauses.awk"

# ns_usage_retire <nightshift-dir> <shift-id> — move a finished shift's accounting aside.
#
# `usage/` holds one shift's readings: the offsets it had reached, the marks it took, the totals it
# accumulated. Left in place, the next shift opens transcripts at the previous shift's offsets and
# adds to the previous shift's totals, and the two nights become one number nobody can separate.
# Renaming rather than deleting keeps the record: Archive files `usage-*` with everything else.
#
# Silent when there is nothing to retire, which is the ordinary case for a first shift.
ns_usage_retire() {
  local ns="$1" id="$2" dir dest
  dir="$(ns_usage_dir "$ns")"
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  case "$id" in '' | */* | .*) id="" ;; esac
  [ -n "$id" ] || id="$(date +%Y%m%dT%H%M%SZ)"
  ns_layout_set dest "$ns" usage-shift "$id"
  # A second shift ending under the same id would otherwise clobber the first one's record.
  [ ! -e "$dest" ] || ns_layout_set dest "$ns" usage-shift "$id-$(date +%s)"
  mv "$dir" "$dest" || return 1
  printf '%s' "$dest"
}

# ns_usage_snapshot <nightshift-dir> <shift-id> — copy the live readings to the ended shift's own
# folder, the one ns_usage_retire would have moved them to, and leave the live readings in place
# for the shift that continues the same items. Prints the copy's path.
ns_usage_snapshot() {
  local ns="$1" id="$2" dir dest
  dir="$(ns_usage_dir "$ns")"
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  case "$id" in '' | */* | .*) id="" ;; esac
  [ -n "$id" ] || id="$(date +%Y%m%dT%H%M%SZ)"
  ns_layout_set dest "$ns" usage-shift "$id"
  [ ! -e "$dest" ] || ns_layout_set dest "$ns" usage-shift "$id-$(date +%s)"
  cp -Rp "$dir" "$dest" || return 1
  printf '%s' "$dest"
}

# ns_usage_dir <nightshift-dir> — where snapshots live. Created on demand.
ns_usage_dir() { ns_layout_path "$1" usage; }

# ns_usage_kv <key> <value> — one field of a snapshot, or nothing when the host did not report it.
# A dimension the host does not report is absent, never zero: zero is a measurement.
ns_usage_kv() {
  case "${2:-}" in
    '' | null) return 0 ;;
    *[!0-9]*) return 0 ;;
  esac
  printf '%s=%s' "$1" "$2"
}

# _ns_usage_join <kv>... — the fields that were reported, comma-separated.
_ns_usage_join() {
  local out="" one
  for one in "$@"; do
    [ -n "$one" ] || continue
    [ -z "$out" ] || out="$out,"
    out="$out$one"
  done
  printf '%s' "$out"
}

# ns_usage_field <snapshot-fields> <key> — one dimension out of a snapshot, or empty.
ns_usage_field() {
  local rest="$1" pair
  while [ -n "$rest" ]; do
    pair="${rest%%,*}"
    case "$rest" in *,*) rest="${rest#*,}" ;; *) rest="" ;; esac
    case "$pair" in
      "$2="*)
        printf '%s' "${pair#*=}"
        return 0
        ;;
    esac
  done
  return 1
}

# ns_usage_read_claude <transcript> [offset] — the cumulative counter from a Claude Code session
# transcript, and the byte offset read to. Prints:
#
#   <fields>\t<offset>\t<model>\t<responses>
#
# One API response is written as several lines, one per content block, and every one of them
# repeats the same usage. Summing lines instead of responses inflates the total — measured at
# 2,421 usage lines for 1,526 responses on a real session, and the ratio varies with how many
# blocks a response has, so the rule is deduplicate, never divide by a constant. Identity is
# `requestId`, falling back to `message.id`.
#
# Reading is incremental: pass the offset from the previous read and only the appended bytes are
# parsed. The counter returned is still cumulative, because the caller adds this read's totals to
# what it had. Anthropic reports cache creation and cache read separately from input; they are
# additive, and this keeps them that way.
ns_usage_read_claude() {
  local file="$1" offset="${2:-0}" carry="${3:-}" size bin
  [ -f "$file" ] && [ ! -L "$file" ] || return 1
  size="$(ns_file_size "$file")" || return 1
  case "$offset" in '' | *[!0-9]*) offset=0 ;; esac
  # A transcript that shrank is a different file under the same name: start over rather than read
  # from an offset into content that is not the content it was measured against. The carried
  # identity goes with it — it describes a file that is no longer there.
  [ "$offset" -le "$size" ] || { offset=0; carry=""; }
  if [ "$offset" -eq "$size" ]; then
    printf '\t%s\t\t0\t%s' "$size" "$carry"
    return 0
  fi
  bin="$(ns_usage_awk_bin)" || return 1
  tail -c "+$((offset + 1))" "$file" 2>/dev/null |
    "$bin" -v size="$size" -v carry="$carry" -f "$_NS_USAGE_CLAUDE_AWK" 2>/dev/null || return 1
}

# ns_usage_subagents <transcript> — the subagent transcripts belonging to one session, if any.
#
# A Task-spawned agent writes its own file beside the session's, and its usage is there rather
# than in the parent. Only this session's own directory is looked at: nothing scans ~/.claude for
# other sessions.
ns_usage_subagents() {
  local dir base sub
  case "$1" in */*) dir="${1%/*}" ;; *) return 1 ;; esac
  base="${1##*/}"
  sub="$dir/${base%.jsonl}/subagents"
  [ -d "$sub" ] && [ ! -L "$sub" ] || return 1
  find "$sub" -maxdepth 1 -type f -name 'agent-*.jsonl' 2>/dev/null | sort
}

# ns_usage_awk_bin — the awk the readers use, resolved once the way the rules reader resolves it.
ns_usage_awk_bin() { ns_rules_awk_bin; }

# ns_file_size <file> — bytes, portably.
ns_file_size() {
  local n
  n="$(wc -c <"$1" 2>/dev/null | tr -d ' ')" || return 1
  [ -n "$n" ] || return 1
  printf '%s' "$n"
}

# ns_usage_read_codex <rollout> — the cumulative counter from a Codex rollout.
#
# Codex keeps a running total for the session, so reading it is one tail for the last
# `token_count` line rather than a walk over every message. Codex counts `cached_input_tokens`
# inside `input_tokens` (on a real rollout, input + output equalled total_tokens exactly), and the
# reader takes it out so `input` is fresh input, as on every other host. `reasoning_output_tokens`
# stays inside `output_tokens`.
#
# The rollout format is documented as not stable for hooks, so a line that is not the expected
# shape yields nothing and the caller reports `unavailable` with the reason. A partial sum is
# never presented as a complete one.
ns_usage_read_codex() {
  local file="$1" line bin at named
  [ -f "$file" ] && [ ! -L "$file" ] || return 1
  line="$(grep -n '"token_count"' "$file" 2>/dev/null | tail -n1)" || return 1
  [ -n "$line" ] || return 1
  at="${line%%:*}"
  line="${line#*:}"
  # The count names no model: the last line before it that names one says which model spent it.
  named="$(head -n "$at" "$file" | grep '"model":"' 2>/dev/null | tail -n1)" || named=""
  bin="$(ns_usage_awk_bin)" || return 1
  printf '%s\n%s\n' "$named" "$line" | "$bin" -f "$_NS_USAGE_CODEX_AWK" 2>/dev/null || return 1
}

# ns_usage_read_cursor <payload> — the counter from a Cursor stop payload.
#
# Cursor delivers the figures on the hook payload itself; there is no transcript to read, and the
# local agent transcripts carry no usage at all. The fields are optional and undocumented at the
# time of writing, so every one of them is read defensively: a payload without them is not zero
# usage, it is no measurement, and the caller says `unavailable`. Cursor's input overlaps its cache
# figures, and it reports no reasoning or subagent tokens.
ns_usage_read_cursor() {
  local raw="$1" bin
  [ -n "$raw" ] || return 1
  bin="$(ns_usage_awk_bin)" || return 1
  printf '%s\n' "$raw" | "$bin" -f "$_NS_USAGE_CURSOR_AWK" 2>/dev/null || return 1
}

# ---------------------------------------------------------------------------------------------
# Segments and marks
#
# A segment is one continuous counter: one transcript, one CLI worker, one session. Its
# contribution is (current − start), so a segment that begins mid-session contributes only what
# was spent after Nightshift started watching it. When the identity changes — a revival after an
# outage, a fresh worker, a model change, a counter that went backwards — a new segment opens and
# nothing is ever subtracted across the seam.
#
# A mark is that running total at one moment, written at every tick. Item N is the difference
# between mark N-1 and mark N: everything spent between two ticks belongs to the item ticked
# second, its gates and its report section included. Spend before the first item and after the
# last tick is shift overhead, which is the same subtraction against the arm mark and the end.
#
# Two append-only files under .nightshift/run/usage/, and nothing else. No daemon, no timer, no
# polling, no second session.
NS_USAGE_DIMENSIONS='input cache_write cache_read output reasoning'

_ns_usage_state() { printf '%s/segments.tsv' "$(ns_usage_dir "$1")"; }
_ns_usage_marks() { printf '%s/marks.tsv' "$(ns_usage_dir "$1")"; }

# ns_usage_sub <a-fields> <b-fields> — a minus b, dimension by dimension. A dimension neither
# side reports is absent from the answer; a dimension that would go negative is clamped to zero
# and reported as such by the caller opening a new segment instead.
ns_usage_sub() {
  local dim a b out="" one
  for dim in $NS_USAGE_DIMENSIONS; do
    a="$(ns_usage_field "$1" "$dim")" || a=""
    b="$(ns_usage_field "$2" "$dim")" || b=""
    [ -n "$a" ] || continue
    [ -n "$b" ] || b=0
    one=$((a - b))
    [ "$one" -ge 0 ] || one=0
    [ -z "$out" ] || out="$out,"
    out="$out$dim=$one"
  done
  printf '%s' "$out"
}

# ns_usage_add <a-fields> <b-fields> — a plus b, dimension by dimension.
ns_usage_add() {
  local dim a b out=""
  for dim in $NS_USAGE_DIMENSIONS; do
    a="$(ns_usage_field "$1" "$dim")" || a=""
    b="$(ns_usage_field "$2" "$dim")" || b=""
    [ -n "$a$b" ] || continue
    [ -n "$a" ] || a=0
    [ -n "$b" ] || b=0
    [ -z "$out" ] || out="$out,"
    out="$out$dim=$((a + b))"
  done
  printf '%s' "$out"
}

# ns_usage_record <nightshift-dir> <host> <model> <source> <identity> <offset> <fields>
# One reading for one segment. The first reading of an identity is its start; every later reading
# moves its current. A reading lower than the segment's current is a counter that went backwards,
# which is a new counter wearing the same name: it opens a fresh segment rather than producing a
# negative.
ns_usage_record() {
  local ns="$1" host="$2" model="$3" src="$4" id="$5" offset="$6" fields="$7" carry="${8:-}"
  local dir file line found=0 start cur seg tmp dim now live new_id
  [ -n "$id" ] && [ -n "$fields" ] || return 1
  dir="$(ns_usage_dir "$ns")"
  mkdir -p "$dir" 2>/dev/null || return 1
  file="$(_ns_usage_state "$ns")"
  now="$(date +%s)"
  [ -f "$file" ] || : >"$file"
  # A counter that started again reads into the segment it last opened, never back into the first.
  live="$(_ns_usage_live_id "$file" "$id")"
  new_id="$live"
  # A reading can carry usage and no model: the model already recorded for the segment stands, and
  # a segment split off below keeps the model of the session it continues.
  if [ -z "$model" ]; then
    model="$(_ns_usage_seg_field "$file" "$live" 3)" || model=""
  fi
  # Claude's reader hands back only what was appended since the last offset, so its segment total
  # accumulates; the other hosts hand back a counter that is already cumulative for the session.
  if [ "$src" = transcript-incremental ]; then
    seg="$(_ns_usage_seg_field "$file" "$live" 7)" || seg=""
    fields="$(ns_usage_add "${seg:-}" "$fields")"
  fi
  start="$(_ns_usage_seg_field "$file" "$live" 6)" || start=""
  cur="$(_ns_usage_seg_field "$file" "$live" 7)" || cur=""
  if [ -n "$cur" ] && [ "$(ns_usage_sub "$cur" "$fields")" != "$(ns_usage_sub "$cur" "$cur")" ]; then
    # The stored current is higher than the new reading somewhere: a different counter.
    new_id="$id#$now"
    while _ns_usage_seg_field "$file" "$new_id" 1 >/dev/null; do new_id="$new_id+"; done
    start=""
    cur=""
  fi
  # A segment's contribution is what it spent after Nightshift began watching it. Where the reader
  # already hands back only the newly appended spend, that is the contribution outright and the
  # start is zero; where it hands back a counter that was already running, the first reading is
  # the start and only what advances past it counts. A Cursor stop payload is one agent turn's own
  # spend, so it counts from zero too: the next turn reads lower, opens its own segment, and adds
  # its own spend instead of nothing.
  if [ -z "$start" ]; then
    if [ "$src" = transcript-incremental ] || [ "$src" = stop-payload ]; then
      start="$(ns_usage_sub "$fields" "$fields")"
    else
      start="$fields"
    fi
  fi
  tmp="$dir/.segments.$$"
  : >"$tmp" || return 1
  while IFS= read -r line; do
    case "$line" in
      "$new_id	"*) found=1; printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$new_id" "$host" "$model" "$src" "$offset" "$start" "$fields" "$carry" >>"$tmp" ;;
      '') ;;
      *) printf '%s\n' "$line" >>"$tmp" ;;
    esac
  done <"$file"
  [ "$found" -eq 1 ] || printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$new_id" "$host" "$model" "$src" "$offset" "$start" "$fields" "$carry" >>"$tmp"
  mv "$tmp" "$file" 2>/dev/null || { rm -f "$tmp"; return 1; }
}

# _ns_usage_live_id <file> <identity> — the segment an identity reads into now: the last one opened
# under its name, `<identity>` itself or a later `<identity>#<epoch>`.
_ns_usage_live_id() {
  awk -F '\t' -v id="$2" '$1 == id || index($1, id "#") == 1 { last = $1 } END { print (last != "" ? last : id) }' "$1" 2>/dev/null
}

# _ns_usage_seg_field <file> <identity> <column> — one column of a segment, or empty.
_ns_usage_seg_field() {
  local line
  while IFS= read -r line; do
    case "$line" in
      "$2	"*)
        printf '%s' "$line" | cut -f "$3"
        return 0
        ;;
    esac
  done <"$1"
  return 1
}

# ns_usage_total <nightshift-dir> — the running total across every segment: the sum of what each
# one spent after Nightshift started watching it.
ns_usage_total() {
  local file line start cur total=""
  file="$(_ns_usage_state "$1")"
  [ -f "$file" ] || return 1
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    start="$(printf '%s' "$line" | cut -f6)"
    cur="$(printf '%s' "$line" | cut -f7)"
    [ -n "$cur" ] || continue
    total="$(ns_usage_add "$total" "$(ns_usage_sub "$cur" "$start")")"
  done <"$file"
  [ -n "$total" ] || return 1
  printf '%s' "$total"
}

# ns_usage_segments <nightshift-dir> — how many segments this shift has, for the source line.
ns_usage_segments() {
  local file
  file="$(_ns_usage_state "$1")"
  [ -f "$file" ] || { printf '0'; return 0; }
  grep -c . "$file" 2>/dev/null || printf '0'
}

# ns_usage_hosts <nightshift-dir> — the host and model behind the readings, for the source line.
# More than one host in a shift is reported as such rather than silently summed.
ns_usage_hosts() {
  local file
  file="$(_ns_usage_state "$1")"
  [ -f "$file" ] || return 1
  # paste would cycle `;` and a space as two delimiters, so the pairs are joined here instead.
  cut -f2,3 "$file" 2>/dev/null | sort -u | tr '\t' ' ' | awk 'NF { printf "%s%s", sep, $0; sep = "; " }'
}

# The measured source for the bound conversation. An older conversation's counters cannot supply
# a model or a measured zero for a session that has no reading of its own.
ns_usage_bound_source() {
  local ns="$1" host="$2" id file found
  file="$(_ns_usage_state "$ns")"
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  # A host that carries its figures on the payload keys them by conversation; the others by the
  # transcript the record names.
  if [ "$(ns_host_field "$host" USAGE_SOURCE)" = payload ]; then
    id="$(ns_session_line "$ns" 1)"
    if [ "$(ns_host_field "$host" CLI_WORKER)" = 1 ] && ns_cursor_worker_ran "$ns"; then id="$(ns_cursor_worker_id "$ns")"; fi
    [ -n "$id" ] || return 0
    id="$host:$id"
  else
    id="$(ns_session_line "$ns" 2)"
    [ -n "$id" ] || return 0
  fi
  found="$(NS_USAGE_BOUND_ID="$id" awk -F '\t' -v host="$host" -v source_kind="$(ns_host_field "$host" USAGE_SOURCE)" \
    -f "$_ns_usage_dir/usage-bound-source.awk" "$file")"
  # A CLI worker's reading is keyed by the chat it ran, which is not always the session line.
  # A row written after the worker has exited still names that model.
  if [ -z "$found" ] && [ "$(ns_host_field "$host" CLI_WORKER)" = 1 ]; then
    id="$(ns_cursor_worker_id "$ns" 2>/dev/null || true)"
    if [ -n "$id" ]; then
      found="$(NS_USAGE_BOUND_ID="$host:$id" awk -F '\t' -v host="$host" -v source_kind="$(ns_host_field "$host" USAGE_SOURCE)" \
        -f "$_ns_usage_dir/usage-bound-source.awk" "$file")"
    fi
  fi
  printf '%s' "$found"
}

# ns_usage_mark <nightshift-dir> <label> [kind] [epoch] [total] [host-totals] — the running total
# and the clock at one moment, closing the span that ran since the mark before it and charging it
# to <label>. A given total and host totals stand for that moment instead of the running ones.
#
# Written when the shift arms, at every tick, when the item being worked changes, and when a shift
# ends with an item open. Time is measured exactly like tokens: one cumulative counter, marks on it
# at the boundaries, deltas for everything else. Only a tick mark says the item is done; a mark
# written before kinds existed is a tick.
#
# The fifth column is the running total per host and model (ns_usage_host_totals), so the span a
# mark closes can name who spent it.
ns_usage_mark() {
  local ns="$1" label="$2" kind="${3:-tick}" at="${4:-}" dir file total hosts
  dir="$(ns_usage_dir "$ns")"
  mkdir -p "$dir" 2>/dev/null || return 1
  file="$(_ns_usage_marks "$ns")"
  total="${5:-}"
  hosts="${6:-}"
  [ -n "$total" ] || total="$(ns_usage_total "$ns")" || total=""
  [ -n "$hosts" ] || hosts="$(ns_usage_host_totals "$ns")" || hosts=""
  [ -n "$at" ] || at="$(date +%s)"
  printf '%s\t%s\t%s\t%s\t%s\n' "$at" "$label" "$total" "$kind" "$hosts" >>"$file" 2>/dev/null ||
    return 1
}

# _ns_usage_line_epoch <transcript-line> — the epoch of the line's own `timestamp`
# (YYYY-MM-DDTHH:MM:SS, optional fraction, Z), as Codex rollouts and Claude transcripts write it.
_ns_usage_line_epoch() {
  local iso
  iso="$(printf '%s' "$1" | sed -n 's/.*"timestamp":"\([0-9-]*T[0-9:]*\)[.0-9]*Z".*/\1/p' | head -n1)"
  [ -n "$iso" ] || return 1
  date -j -u -f '%Y-%m-%dT%H:%M:%S' "$iso" +%s 2>/dev/null || date -u -d "$iso" +%s 2>/dev/null
}

# ns_usage_late_tick <nightshift-dir> <item-label> <since-epoch> — when a session transcript shows
# the item's box ticked well before now (its hooks did not run then, so nothing recorded the
# tick), print `epoch<TAB>total<TAB>host-totals` for that moment: the time of the earliest line after
# <since> that edits the box from open to ticked, in any session transcript, and the running totals
# with everything that session spent after that line taken back out. A line that only quotes the
# ticked box, as a read or a message does, is not the edit. Status 1 when no transcript shows the
# edit or the tick is recent.
ns_usage_late_tick() {
  local ns="$1" label="$2" since="${3:-0}" state title ticked open path host model kind start cur num at
  local best_at="" best_path="" best_kind="" best_key="" best_cur="" reading spent total hosts out part
  state="$(_ns_usage_state "$ns")"
  [ -f "$state" ] || return 1
  # The box as the punch list writes it: the number and the title's opening words. A title's
  # quotes or backslashes are escaped in a transcript, so the needle stops before the first one.
  title="${label%%[\"\\]*}"
  title="${title:0:40}"
  ticked="[x] **$title"
  open="[ ] **$title"
  while IFS=$'\t' read -r path host model kind _ start cur _; do
    case "$kind" in rollout | transcript | transcript-incremental) ;; *) continue ;; esac
    [ -n "$cur" ] && [ -f "$path" ] && [ ! -L "$path" ] || continue
    while IFS= read -r num; do
      at="$(_ns_usage_line_epoch "$(sed -n "${num}p" "$path")")" || continue
      [ "$at" -ge "$since" ] || continue
      if [ -z "$best_at" ] || [ "$at" -lt "$best_at" ]; then
        best_at="$at" best_path="$path" best_kind="$kind" best_key="$host/${model:--}" best_cur="$cur"
      fi
      break
    done < <(grep -n -F -- "$ticked" "$path" 2>/dev/null | grep -F -- "$open" | cut -d: -f1)
  done <"$state"
  [ -n "$best_at" ] || return 1
  # A tick recorded within two minutes of it happening needs no correction.
  [ $(($(date +%s) - best_at)) -gt 120 ] || return 1
  # The reading at the tick is what the transcript had spent up through that moment.
  reading="$(ns_usage_transcript_spent "$best_path" "$best_kind" 0 "$best_at")" || return 1
  spent="$(ns_usage_sub "$best_cur" "$reading")"
  total="$(ns_usage_sub "$(ns_usage_total "$ns")" "$spent")"
  hosts="$(ns_usage_host_totals "$ns")" || hosts=""
  out=""
  while IFS= read -r part; do
    [ -n "$part" ] || continue
    if [ "${part%%:*}" = "$best_key" ]; then part="$best_key:$(ns_usage_sub "${part#*:}" "$spent")"; fi
    out="${out:+$out;}$part"
  done < <(printf '%s\n' "$hosts" | tr ';' '\n')
  printf '%s\t%s\t%s\n' "$best_at" "$total" "$out"
}

# _ns_usage_read_kind <source> — the reader a segment's source uses. Claude's incremental source
# is the same transcript the whole-file reader sums.
_ns_usage_read_kind() {
  case "$1" in
    rollout) printf 'rollout' ;;
    transcript | transcript-incremental) printf 'transcript' ;;
    *) return 1 ;;
  esac
}

# _ns_usage_cut_line <path> <epoch> — the 1-based index of the last line that is not past <epoch>.
# A line with no timestamp of its own stays with the lines before it, until a later line is past
# the bound. 0 when every timestamped line is past <epoch>.
_ns_usage_cut_line() {
  local path="$1" bound="$2" n=0 line at last=0 past=0
  case "$bound" in '' | *[!0-9]*) return 1 ;; esac
  while IFS= read -r line || [ -n "$line" ]; do
    n=$((n + 1))
    at="$(_ns_usage_line_epoch "$line" 2>/dev/null)" || at=""
    if [ -z "$at" ]; then
      [ "$past" -eq 0 ] && last=$n
      continue
    fi
    if [ "$at" -le "$bound" ]; then
      last=$n
    else
      past=1
    fi
  done <"$path"
  printf '%s' "$last"
}

# _ns_usage_prefix_reading <path> <kind> <line> — the counter on the first <line> lines.
_ns_usage_prefix_reading() {
  local path="$1" kind="$2" line="$3" cut reading
  case "$line" in '' | *[!0-9]* | 0) return 1 ;; esac
  kind="$(_ns_usage_read_kind "$kind")" || return 1
  cut="$(mktemp "${TMPDIR:-/tmp}/ns-cut.XXXXXX")" || return 1
  if ! head -n "$line" "$path" >"$cut"; then
    rm -f "$cut"
    return 1
  fi
  case "$kind" in
    rollout) reading="$(ns_usage_read_codex "$cut" | cut -f1)" ;;
    *) reading="$(ns_usage_read_claude "$cut" 0 | cut -f1)" ;;
  esac
  rm -f "$cut"
  [ -n "$reading" ] || return 1
  printf '%s' "$reading"
}

# ns_usage_transcript_spent <path> <kind> <start-epoch> <end-epoch> — what the transcript records
# as spent after <start> and up through <end>. The file is cut at each moment and the earlier
# reading is taken off the later one, so a cumulative counter and a summed transcript answer the
# same way. Nothing is filled in. A start of 0 is the beginning of the file. Status 1 when the
# file cannot be read or the later moment has no counter.
ns_usage_transcript_spent() {
  local path="$1" kind="$2" start="${3:-0}" end="${4:-0}" start_line end_line later earlier
  [ -f "$path" ] && [ ! -L "$path" ] || return 1
  _ns_usage_read_kind "$kind" >/dev/null || return 1
  case "$start" in '' | *[!0-9]*) return 1 ;; esac
  case "$end" in '' | *[!0-9]*) return 1 ;; esac
  end_line="$(_ns_usage_cut_line "$path" "$end")" || return 1
  [ "$end_line" -gt 0 ] || return 1
  later="$(_ns_usage_prefix_reading "$path" "$kind" "$end_line")" || return 1
  start_line="$(_ns_usage_cut_line "$path" "$start")" || return 1
  earlier=""
  if [ "$start_line" -gt 0 ]; then
    earlier="$(_ns_usage_prefix_reading "$path" "$kind" "$start_line")" || earlier=""
  fi
  printf '%s' "$(ns_usage_sub "$later" "$earlier")"
}

# _ns_usage_last_epoch <path> — the latest timestamp the file itself carries.
_ns_usage_last_epoch() {
  local path="$1" line at last=""
  while IFS= read -r line || [ -n "$line" ]; do
    at="$(_ns_usage_line_epoch "$line" 2>/dev/null)" || continue
    if [ -z "$last" ] || [ "$at" -gt "$last" ]; then last="$at"; fi
  done <"$path"
  [ -n "$last" ] || return 1
  printf '%s' "$last"
}

# _ns_usage_earliest_tick <path> <label> <since-epoch> — the epoch of the earliest line after
# <since> that edits this item's box from open to ticked. A line that only quotes the ticked box
# is not the edit.
_ns_usage_earliest_tick() {
  local path="$1" label="$2" since="$3" title ticked open num at best=""
  title="${label%%[\"\\]*}"
  title="${title:0:40}"
  ticked="[x] **$title"
  open="[ ] **$title"
  while IFS= read -r num; do
    at="$(_ns_usage_line_epoch "$(sed -n "${num}p" "$path")" 2>/dev/null)" || continue
    [ "$at" -gt "$since" ] || continue
    if [ -z "$best" ] || [ "$at" -lt "$best" ]; then best="$at"; fi
    break
  done < <(grep -n -F -- "$ticked" "$path" 2>/dev/null | grep -F -- "$open" | cut -d: -f1)
  [ -n "$best" ] || return 1
  printf '%s' "$best"
}

# _ns_usage_hosts_add <host-totals> <key> <fields> — <fields> added to the one host and model.
_ns_usage_hosts_add() {
  local hosts="$1" key="$2" add="$3" part k rest out="" found=0
  [ -n "$key" ] && [ -n "$add" ] || {
    printf '%s' "$hosts"
    return 0
  }
  while IFS= read -r part; do
    [ -n "$part" ] || continue
    k="${part%%:*}"
    rest="${part#*:}"
    if [ "$k" = "$key" ]; then
      rest="$(ns_usage_add "$rest" "$add")"
      found=1
    fi
    out="${out:+$out$'\n'}$k:$rest"
  done < <(printf '%s\n' "$hosts" | tr ';' '\n')
  [ "$found" -eq 1 ] || out="${out:+$out$'\n'}$key:$add"
  printf '%s\n' "$out" | sed '/^$/d' | LC_ALL=C sort | awk '{ printf "%s%s", sep, $0; sep = ";" }'
}

# _ns_usage_limit_intervals <path> <kind> — one `failed<TAB>next` line per usage-limit pause in
# the file. <next> is the epoch the following turn starts, empty when the file never shows it.
# Codex fails on task_complete; Claude Code fails on its own limit note. The model's reply after
# the note is not a new turn.
_ns_usage_limit_intervals() {
  local path="$1" kind="$2" line at failed="" next=""
  kind="$(_ns_usage_read_kind "$kind")" || return 0
  while IFS= read -r line || [ -n "$line" ]; do
    at="$(_ns_usage_line_epoch "$line" 2>/dev/null)" || at=""
    case "$kind" in
      rollout)
        if [ -n "$failed" ] && printf '%s' "$line" | grep -q '"type":"task_started"'; then
          [ -n "$at" ] && printf '%s\t%s\n' "$failed" "$at"
          failed=""
          continue
        fi
        if printf '%s' "$line" | grep -q 'usage_limit_exceeded'; then
          if [ -z "$at" ]; then
            at="$(printf '%s' "$line" | grep -oE '"completed_at":[0-9]+' | head -n1 | cut -d: -f2)"
          fi
          [ -n "$at" ] || continue
          [ -n "$failed" ] && printf '%s\t\n' "$failed"
          failed="$at"
        fi
        ;;
      *)
        if [ -n "$failed" ] && printf '%s' "$line" | grep -q '"type":"user"' &&
          ! printf '%s' "$line" | grep -q '"isMeta":true' &&
          ! printf '%s' "$line" | grep -q '"tool_use_id"' &&
          ! printf '%s' "$line" | grep -q 'Usage limit reached'; then
          [ -n "$at" ] && printf '%s\t%s\n' "$failed" "$at"
          failed=""
        fi
        if printf '%s' "$line" | grep -q 'Usage limit reached' &&
          printf '%s' "$line" | grep -q '"isMeta":true' && [ -n "$at" ]; then
          [ -n "$failed" ] && printf '%s\t\n' "$failed"
          failed="$at"
        fi
        ;;
    esac
  done <"$path"
  [ -z "$failed" ] || printf '%s\t\n' "$failed"
}

# _ns_usage_note_limit_pause <nightshift-dir> <failed> <next> — the pause the transcript shows,
# from the failed turn to the next turn that starts. An estimated usage-limit pause already
# written inside that gap is the same pause and is replaced, not added.
_ns_usage_note_limit_pause() {
  local ns="$1" failed="$2" next="$3" dir file tmp line at reason kept=0
  case "$failed" in '' | *[!0-9]*) return 1 ;; esac
  case "$next" in '' | *[!0-9]*) next="" ;; esac
  [ -z "$next" ] || [ "$next" -gt "$failed" ] || return 0
  dir="$(ns_usage_dir "$ns")"
  mkdir -p "$dir" 2>/dev/null || return 1
  file="$dir/pauses.tsv"
  [ ! -L "$file" ] || return 1
  tmp="$file.$$"
  : >"$tmp" || return 1
  if [ -f "$file" ]; then
    while IFS= read -r line || [ -n "$line" ]; do
      [ -n "$line" ] || continue
      at="$(printf '%s' "$line" | cut -f1)"
      reason="$(printf '%s' "$line" | cut -f2)"
      if [ "$reason" = "usage limit" ] && [ "$at" != "$failed" ] && [ -n "$next" ] &&
        [ "$at" -ge "$failed" ] 2>/dev/null && [ "$at" -lt "$next" ]; then
        continue
      fi
      printf '%s\n' "$line" >>"$tmp" || {
        rm -f "$tmp"
        return 1
      }
      [ "$at" = "$failed" ] && [ "$reason" = "usage limit" ] && kept=1
    done <"$file"
  fi
  if [ "$kept" -eq 0 ]; then
    printf '%s\tusage limit\n' "$failed" >>"$tmp" || {
      rm -f "$tmp"
      return 1
    }
  fi
  mv "$tmp" "$file" || {
    rm -f "$tmp"
    return 1
  }
  if [ -n "$next" ]; then
    ns_usage_resume "$ns" "$next" || return 1
  else
    : >"$dir/pause-open" 2>/dev/null || return 1
  fi
}

# _ns_usage_apply_limits <ns> <start> <end> — record every usage-limit pause the transcripts show
# inside the span.
_ns_usage_apply_limits() {
  local ns="$1" start="$2" end="$3" state path kind failed next seen=" "
  state="$(_ns_usage_state "$ns")"
  [ -f "$state" ] || return 0
  while IFS=$'\t' read -r path _ _ kind _ _ _ _; do
    _ns_usage_read_kind "$kind" >/dev/null || continue
    [ -f "$path" ] && [ ! -L "$path" ] || continue
    case "$seen" in *" $path "*) continue ;; esac
    seen="$seen$path "
    while IFS=$'\t' read -r failed next; do
      case "$failed" in '' | *[!0-9]*) continue ;; esac
      [ "$failed" -gt "$start" ] && [ "$failed" -le "$end" ] || continue
      _ns_usage_note_limit_pause "$ns" "$failed" "$next" || return 1
    done < <(_ns_usage_limit_intervals "$path" "$kind")
  done <"$state"
}

# _ns_usage_window <ns> <start> <end> — tokens spent in the span across every transcript, and the
# host totals for that spend alone. `fields<TAB>hosts`. Status 1 when no transcript has a counter
# at the end of the span.
_ns_usage_window() {
  local ns="$1" start="$2" end="$3" state path host model kind part spent="" hosts="" key any=0 seen=" "
  state="$(_ns_usage_state "$ns")"
  [ -f "$state" ] || return 1
  while IFS=$'\t' read -r path host model kind _ _ _ _; do
    _ns_usage_read_kind "$kind" >/dev/null || continue
    [ -f "$path" ] && [ ! -L "$path" ] || continue
    case "$seen" in *" $path "*) continue ;; esac
    seen="$seen$path "
    part="$(ns_usage_transcript_spent "$path" "$kind" "$start" "$end")" || continue
    any=1
    spent="$(ns_usage_add "$spent" "$part")"
    key="$host/${model:--}"
    hosts="$(_ns_usage_hosts_add "$hosts" "$key" "$part")"
  done <"$state"
  [ "$any" -eq 1 ] || return 1
  printf '%s\t%s\n' "$spent" "$hosts"
}

# _ns_usage_merge_hosts <base> <added> — <added> is itself `host/model:fields` joined by `;`.
_ns_usage_merge_hosts() {
  local base="$1" extra="$2" part
  [ -n "$extra" ] || {
    printf '%s' "$base"
    return 0
  }
  while IFS= read -r part; do
    [ -n "$part" ] || continue
    base="$(_ns_usage_hosts_add "$base" "${part%%:*}" "${part#*:}")"
  done < <(printf '%s\n' "$extra" | tr ';' '\n')
  printf '%s' "$base"
}

# _ns_usage_span_marked <marks> <start> <end> — status 0 when a hook wrote a mark inside the span.
# The arm mark is the shift's start, not a mark on an item.
_ns_usage_span_marked() {
  awk -F '\t' -v start="$2" -v end="$3" '
    $1 ~ /^[0-9]+$/ && $2 != "arm" && ($1 + 0) > start && ($1 + 0) <= end { found = 1 }
    END { exit found ? 0 : 1 }
  ' "$1"
}

# _ns_usage_redraw_morning <nightshift-dir> <project> — an existing morning page is rendered again
# from the records. A shift that has no page yet is left for clock-out to write.
_ns_usage_redraw_morning() {
  local ns="$1" project="$2" dir page renderer err
  dir="$(ns_receipts_dir "$project" 2>/dev/null)" || return 0
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 0
  renderer="$_ns_usage_dir/../runtime/morning-receipt.sh"
  [ -f "$renderer" ] || return 0
  for page in "$dir"/morning-*.md; do
    [ -f "$page" ] && [ ! -L "$page" ] || continue
    if ! err="$(bash "$renderer" --project "$project" --out "$page" 2>&1)"; then
      ns_shift_log "$ns" "usage: morning page not redrawn ($(printf '%s' "$err" | head -n1))"
    fi
  done
}

# _ns_usage_ensure_gate — the receipt redraw lives with the clock-out gate. Load it once when a
# caller that does not already have it asks for a rebuild.
_ns_usage_ensure_gate() {
  command -v ns_gate_session_row >/dev/null 2>&1 && return 0
  [ -z "${_NS_USAGE_GATE_LOADING:-}" ] || return 1
  _NS_USAGE_GATE_LOADING=1
  # shellcheck source=plugins/nightshift/hooks/shared/gate-core.sh
  . "$_ns_usage_dir/../hooks/shared/gate-core.sh"
  unset _NS_USAGE_GATE_LOADING
  command -v ns_gate_session_row >/dev/null 2>&1
}

# ns_usage_rebuild_unhooked <nightshift-dir> <project> — read time and tokens from the host
# transcript for every item worked after the last hook mark. A tick the transcript shows closes
# that item; an item still open runs to the last line the transcript has. A usage-limit pause in
# the span runs from the failed turn to the next turn that starts. The receipt, the index and an
# existing morning page are redrawn the way a late tick redraws them. An item whose span already
# holds a hook mark is left as it was recorded. Nothing is estimated: a span the transcript cannot
# account for is skipped.
ns_usage_rebuild_unhooked() {
  local ns="$1" project="$2" marks list last last_at last_total last_hosts events label epoch
  local start end kind window spent hosts total_at hosts_at active punch wrote=0 path at part
  [ -d "$ns" ] && [ -d "$project" ] || return 0
  ns_receipts_enabled "$project" || return 0
  marks="$(_ns_usage_marks "$ns")"
  [ -s "$marks" ] && [ ! -L "$marks" ] || return 0
  [ -f "$(_ns_usage_state "$ns")" ] || return 0
  _ns_usage_ensure_gate || true
  ns_layout_set list "$ns" punch-list
  [ -f "$list" ] && [ ! -L "$list" ] || return 0
  last="$(tail -n1 "$marks")"
  last_at="$(printf '%s' "$last" | cut -f1)"
  last_total="$(printf '%s' "$last" | cut -f3)"
  last_hosts="$(printf '%s' "$last" | cut -f5)"
  case "$last_at" in '' | *[!0-9]*) return 0 ;; esac
  events="$(mktemp "${TMPDIR:-/tmp}/ns-span.XXXXXX")" || return 1
  while IFS=$'\t' read -r label _; do
    [ -n "$label" ] || continue
    epoch=""
    while IFS=$'\t' read -r path _ _ kind _ _ _ _; do
      _ns_usage_read_kind "$kind" >/dev/null || continue
      [ -f "$path" ] && [ ! -L "$path" ] || continue
      if at="$(_ns_usage_earliest_tick "$path" "$label" "$last_at")"; then
        if [ -z "$epoch" ] || [ "$at" -lt "$epoch" ]; then epoch="$at"; fi
      fi
    done <"$(_ns_usage_state "$ns")"
    [ -n "$epoch" ] || continue
    printf '%s\t%s\n' "$epoch" "$label" >>"$events"
  done < <(ns_item_rows "$list" all)
  start="$last_at"
  while IFS=$'\t' read -r end label; do
    [ -n "$end" ] && [ -n "$label" ] || continue
    [ "$end" -gt "$start" ] || continue
    if _ns_usage_span_marked "$marks" "$start" "$end"; then
      last="$(awk -F '\t' -v end="$end" '$1 ~ /^[0-9]+$/ && ($1 + 0) <= end { t = $3; h = $5 } END { printf "%s\t%s", t, h }' "$marks")"
      last_total="$(printf '%s' "$last" | cut -f1)"
      last_hosts="$(printf '%s' "$last" | cut -f2-)"
      start="$end"
      continue
    fi
    _ns_usage_apply_limits "$ns" "$start" "$end" || true
    window="$(_ns_usage_window "$ns" "$start" "$end")" || {
      start="$end"
      continue
    }
    spent="$(printf '%s' "$window" | cut -f1)"
    hosts="$(printf '%s' "$window" | cut -f2)"
    [ -n "$spent" ] || {
      start="$end"
      continue
    }
    total_at="$(ns_usage_add "$last_total" "$spent")"
    hosts_at="$(_ns_usage_merge_hosts "$last_hosts" "$hosts")"
    if ! ns_usage_mark "$ns" "$label" tick "$end" "$total_at" "$hosts_at"; then
      rm -f "$events"
      return 1
    fi
    wrote=1
    ns_shift_log "$ns" "usage: \"$label\" had no hook mark in its span; its time and tokens come from the session transcript"
    if command -v ns_gate_session_row >/dev/null 2>&1; then
      ns_gate_session_row "$ns" "$project" "$label" ticked || true
    fi
    if [ "$(ns_usage_active "$ns")" = "$label" ]; then ns_usage_set_active "$ns"; fi
    last_total="$total_at"
    last_hosts="$hosts_at"
    last_at="$end"
    start="$end"
    marks="$(_ns_usage_marks "$ns")"
  done < <(sort -n -k1,1 "$events")
  rm -f "$events"
  active="$(ns_usage_active "$ns")"
  punch="$list"
  if [ -n "$active" ] && ns_item_rows "$punch" open | cut -f1 | grep -qxF -- "$active"; then
    end=""
    while IFS=$'\t' read -r path _ _ kind _ _ _ _; do
      _ns_usage_read_kind "$kind" >/dev/null || continue
      [ -f "$path" ] && [ ! -L "$path" ] || continue
      if at="$(_ns_usage_last_epoch "$path")" && { [ -z "$end" ] || [ "$at" -gt "$end" ]; }; then
        end="$at"
      fi
    done <"$(_ns_usage_state "$ns")"
    if [ -n "$end" ] && [ "$end" -gt "$start" ] && ! _ns_usage_span_marked "$marks" "$start" "$end"; then
      _ns_usage_apply_limits "$ns" "$start" "$end" || true
      if window="$(_ns_usage_window "$ns" "$start" "$end")"; then
        spent="$(printf '%s' "$window" | cut -f1)"
        hosts="$(printf '%s' "$window" | cut -f2)"
        if [ -n "$spent" ]; then
          total_at="$(ns_usage_add "$last_total" "$spent")"
          hosts_at="$(_ns_usage_merge_hosts "$last_hosts" "$hosts")"
          if ns_usage_mark "$ns" "$active" pause "$end" "$total_at" "$hosts_at"; then
            wrote=1
            ns_shift_log "$ns" "usage: \"$active\" had no hook mark in its span; its time and tokens come from the session transcript"
            if command -v ns_gate_session_row >/dev/null 2>&1; then
              ns_gate_session_row "$ns" "$project" "$active" paused || true
            fi
            ns_usage_set_active "$ns"
          fi
        fi
      fi
    fi
  fi
  [ "$wrote" -eq 1 ] || return 0
  ns_receipts_write_index "$project" || true
  _ns_usage_redraw_morning "$ns" "$project" || true
}

# ns_usage_host_totals <nightshift-dir> — the running total of each host and model, the same sum
# ns_usage_total takes but kept apart: `host/model:fields` joined by `;`, sorted by host and model.
# A segment that never named its model is `host/-`.
ns_usage_host_totals() {
  local file line host model start cur key keys="" out="" k found
  file="$(_ns_usage_state "$1")"
  [ -f "$file" ] || return 1
  local -a names=() sums=()
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    host="$(printf '%s' "$line" | cut -f2)"
    model="$(printf '%s' "$line" | cut -f3)"
    start="$(printf '%s' "$line" | cut -f6)"
    cur="$(printf '%s' "$line" | cut -f7)"
    if [ -z "$cur" ] || [ -z "$host" ]; then continue; fi
    key="$host/${model:--}"
    found=""
    for k in "${!names[@]}"; do
      if [ "${names[$k]}" = "$key" ]; then
        found="$k"
        break
      fi
    done
    if [ -z "$found" ]; then
      names+=("$key")
      sums+=("")
      found=$((${#names[@]} - 1))
    fi
    sums[found]="$(ns_usage_add "${sums[$found]}" "$(ns_usage_sub "$cur" "$start")")"
  done <"$file"
  [ "${#names[@]}" -gt 0 ] || return 1
  keys="$(for k in "${!names[@]}"; do printf '%s\t%s\n' "${names[$k]}" "${sums[$k]}"; done | LC_ALL=C sort)"
  while IFS=$'\t' read -r key line; do
    [ -z "$out" ] || out="$out;"
    out="$out$key:$line"
  done <<<"$keys"
  printf '%s' "$out"
}

# ns_usage_span_hosts <earlier-host-totals> <later-host-totals> — the hosts and models whose total
# moved between two marks, `host/model` joined by `+` in sorted order. Empty when none did.
ns_usage_span_hosts() {
  local earlier="$1" later="$2" entry key now was out=""
  [ -n "$later" ] || return 0
  while IFS= read -r entry; do
    [ -n "$entry" ] || continue
    key="${entry%%:*}"
    now="${entry#*:}"
    was="$(printf '%s\n' "$earlier" | tr ';' '\n' | awk -v k="$key" 'index($0, k ":") == 1 { print substr($0, length(k) + 2); exit }')"
    [ "$(ns_usage_sub "$now" "$was")" != "$(ns_usage_sub "$now" "$now")" ] || continue
    [ -z "$out" ] || out="$out+"
    out="$out$key"
  done < <(printf '%s\n' "$later" | tr ';' '\n')
  printf '%s' "$out"
}

# ns_usage_active <nightshift-dir> — the item the running span is being charged to, or nothing.
ns_usage_active() {
  local file line=""
  file="$(ns_usage_dir "$1")/active"
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  IFS= read -r line <"$file" || [ -n "$line" ] || return 0
  printf '%s' "$line"
}

# Receipt writes newer than this file can move the active item after Start.
ns_usage_start_ref() { printf '%s/item-start' "$(ns_usage_dir "$1")"; }

# ns_usage_set_active <nightshift-dir> [label] — charge the running span to <label> from here on;
# no label clears it.
ns_usage_set_active() {
  local dir file
  dir="$(ns_usage_dir "$1")"
  file="$dir/active"
  [ ! -L "$file" ] || rm -f "$file"
  if [ -z "${2:-}" ]; then
    rm -f "$file" 2>/dev/null || :
    return 0
  fi
  mkdir -p "$dir" 2>/dev/null || return 1
  printf '%s\n' "$2" >"$file" 2>/dev/null || return 1
}

# ns_usage_carries_open <nightshift-dir> <punch-list> — the live readings already hold spend for an
# item that is still open: the running span is charged to one, or a closed span names one.
#
# Reset drops every marker that says a shift was interrupted, so Start cannot tell from markers
# alone that the work goes on. The readings can: an open item they already charged is continued.
ns_usage_carries_open() {
  local ns="$1" list="$2" open active file
  open="$(ns_item_rows "$list" open | cut -f1)"
  [ -n "$open" ] || return 1
  active="$(ns_usage_active "$ns")"
  if [ -n "$active" ] && printf '%s\n' "$open" | grep -qxF -- "$active"; then
    return 0
  fi
  file="$(_ns_usage_marks "$ns")"
  [ -f "$file" ] && [ ! -L "$file" ] || return 1
  cut -f2 "$file" | grep -qxF -f <(printf '%s\n' "$open")
}

# ns_usage_mark_arm <nightshift-dir> [transcript...] — the shift's own start.
#
# Written before the first reading is ever taken, so it stands at zero and the first item is
# credited with everything measured after it. A mark written later would carry whatever had
# already accrued and silently swallow the first item's spend into the baseline.
#
# The transcripts are the shift's other baseline. A conversation that set the night up has already
# written to the file the incremental reader is about to open, and that reader starts from byte 0
# for a transcript it has not seen. Every response spent deciding what to do tonight would then be
# billed to item one. Stamping a segment here at the file's current size means the first real
# reading begins at the end of what was already there. A transcript that appears later — a subagent
# spawned mid-shift — is not stamped, because all of its content is work.
# _ns_usage_seg_baseline <nightshift-dir> <transcript> <offset> — start this transcript here.
#
# One segment line with the offset set to what the file already holds and no spend recorded against
# it. The incremental reader takes its start from column 5, so the first real reading opens the file
# past everything that was written before the shift armed. Never overwrites: a transcript already
# carrying a segment has been read at least once, and its offset is the truth about where reading
# got to.
_ns_usage_seg_baseline() {
  local ns="$1" id="$2" offset="$3" dir file
  [ -n "$id" ] || return 1
  case "$offset" in '' | *[!0-9]*) return 1 ;; esac
  dir="$(ns_usage_dir "$ns")"
  mkdir -p "$dir" 2>/dev/null || return 1
  file="$(_ns_usage_state "$ns")"
  [ -f "$file" ] || : >"$file"
  ! grep -q "^$id	" "$file" 2>/dev/null || return 0
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$id" claude '' transcript-incremental "$offset" '' '' '' >>"$file" 2>/dev/null || return 1
}

ns_usage_mark_arm() {
  local ns="$1" dir file t size generation
  dir="$(ns_usage_dir "$ns")"
  mkdir -p "$dir" 2>/dev/null || return 1
  file="$(_ns_usage_marks "$ns")"
  [ ! -s "$file" ] || return 0
  shift
  for t in "$@"; do
    if ! { [ -n "$t" ] && [ -f "$t" ]; }; then continue; fi
    size="$(ns_file_size "$t")" || continue
    _ns_usage_seg_baseline "$ns" "$t" "$size" || true
  done
  # The sixth cell distinguishes accounting starts even when the clock has not moved.
  generation="$(ns_new_shift_id "$ns")" || return 1
  printf '%s\t%s\t\t\t\t%s\n' "$(date +%s)" arm "$generation" >>"$file" 2>/dev/null || return 1
  _ns_usage_write_inbox_seen "$ns" || return 1
  ns_receipts_write_index "${ns%/.nightshift}"
}

# _ns_usage_write_inbox_seen <nightshift-dir> — every current inbox key, so entries from before the
# shift are never counted against an item. An empty file still marks that the shift looked.
_ns_usage_write_inbox_seen() {
  local dir file kind key
  dir="$(ns_usage_dir "$1")"
  mkdir -p "$dir" 2>/dev/null || return 1
  file="$dir/inbox-seen"
  [ ! -L "$file" ] || return 1
  : >"$file" || return 1
  for kind in parking-lot snag-log; do
    while IFS= read -r key; do
      [ -n "$key" ] || continue
      printf '%s\t%s\n' "$kind" "$key" >>"$file" || return 1
    done < <(ns_inbox_keys "$1" "$kind")
  done
}

# ns_usage_mark_count <nightshift-dir> — how many marks stand.
ns_usage_mark_count() {
  local file
  file="$(_ns_usage_marks "$1")"
  [ -f "$file" ] || { printf '0'; return 0; }
  grep -c . "$file" 2>/dev/null || printf '0'
}

# ns_usage_since_last_mark <nightshift-dir> — what has been spent since the most recent mark, and
# how long ago that mark was: `<fields>\t<seconds>`. Empty fields where nothing is measurable.
ns_usage_since_last_mark() {
  local file last epoch total now
  file="$(_ns_usage_marks "$1")"
  now="$(date +%s)"
  if [ ! -f "$file" ] || [ ! -s "$file" ]; then
    printf '\t0'
    return 0
  fi
  last="$(tail -n1 "$file")"
  epoch="$(printf '%s' "$last" | cut -f1)"
  total="$(ns_usage_total "$1")" || total=""
  case "$epoch" in '' | *[!0-9]*) epoch="$now" ;; esac
  printf '%s\t%s' "$(ns_usage_sub "$total" "$(printf '%s' "$last" | cut -f3)")" "$((now - epoch))"
}

# ns_usage_cursor_turn <nightshift-dir> <turn-identity> — the items ticked inside the Cursor turn
# this reading belongs to, one `label<TAB>mark-number` per line.
#
# Cursor reports usage once per agent turn, when the turn ends, so an item ticked inside a turn
# closes before any reading for it arrives. The turn began where the previous turn's reading was
# taken; `cursor-turn` remembers that point, and a later reading for the same turn keeps it.
ns_usage_cursor_turn() {
  local ns="$1" id="$2" file marks now from last="" was="" at=""
  marks="$(_ns_usage_marks "$ns")"
  [ -f "$marks" ] || return 0
  file="$(ns_usage_dir "$ns")/cursor-turn"
  [ ! -L "$file" ] || rm -f "$file"
  [ ! -f "$file" ] || IFS=$'\t' read -r last was at <"$file" || :
  if [ "$last" = "$id" ]; then from="$was"; else from="$at"; fi
  case "$from" in '' | *[!0-9]*) from=0 ;; esac
  now="$(awk 'END { print NR }' "$marks")"
  [ "$from" -le "$now" ] || from=0
  printf '%s\t%s\t%s\n' "$id" "$from" "$now" >"$file" 2>/dev/null || return 0
  awk -F '\t' -v from="$from" 'NR > from && $4 == "tick" { print $2 "\t" NR }' "$marks"
}

# ---------------------------------------------------------------------------------------------
# Cursor turns
#
# Cursor reports usage once per agent turn, at the turn's end, and a turn routinely spans several
# items. A mark delta would book the whole reading to whichever item is open when it arrives, so
# Cursor's readings are attributed by turn instead: `turns.tsv` records each turn's reading and the
# items it covered, one line per turn:
#
#   <identity>\t<marks-at-arrival>\t<fields>\t<covered>
#
# `covered` is `;`-joined `<label>@<mark-number>` entries for the items ticked inside the turn, and
# `<label>@open` for the item still being worked when it ended, resolved to its mark number when that
# item's session closes. A turn that covered nothing known goes to the session it arrived in. A turn
# that covers one item is that item's reading; one that covers several is one shared reading, shown
# on each of their receipts and never split between them.

_ns_usage_turns() { printf '%s/turns.tsv' "$(ns_usage_dir "$1")"; }

# ns_usage_turn_enc <text> / ns_usage_turn_dec <text> — a label or identity that rides inside a
# covered list or a session-data field: no spaces, tabs, slashes, `;` or `@`, reversible.
ns_usage_turn_enc() { printf '%s' "$1" | sed 's/%/%25/g; s/ /%20/g; s/	/%09/g; s#/#%2F#g; s/;/%3B/g; s/@/%40/g'; }
ns_usage_turn_dec() { printf '%s' "$1" | sed 's/%40/@/g; s/%3B/;/g; s#%2F#/#g; s/%09/	/g; s/%20/ /g; s/%25/%/g'; }

# _ns_usage_turns_replace <nightshift-dir> — the ledger rewritten from stdin, whole or not at all.
_ns_usage_turns_replace() {
  local file tmp
  file="$(_ns_usage_turns "$1")"
  tmp="$file.$$"
  if cat >"$tmp" && mv "$tmp" "$file"; then return 0; fi
  rm -f "$tmp"
  return 1
}

# ns_usage_turn_note <nightshift-dir> <identity> <fields> <covered> — record one turn's reading. A
# turn read again keeps the items it was first found to cover and takes the newer reading.
ns_usage_turn_note() {
  local ns="$1" file marks at
  [ -n "$2" ] && [ -n "$3" ] || return 1
  mkdir -p "$(ns_usage_dir "$ns")" 2>/dev/null || return 1
  file="$(_ns_usage_turns "$ns")"
  [ ! -L "$file" ] || return 1
  if [ -f "$file" ] && cut -f1 "$file" | grep -qxF -- "$2"; then
    awk -F '\t' -v OFS='\t' -v id="$2" -v fields="$3" '$1 == id { $3 = fields } { print }' "$file" |
      _ns_usage_turns_replace "$ns"
    return
  fi
  marks="$(_ns_usage_marks "$ns")"
  at=0
  [ ! -f "$marks" ] || at="$(awk 'END { print NR }' "$marks")"
  printf '%s\t%s\t%s\t%s\n' "$2" "$at" "$3" "$4" >>"$file" 2>/dev/null || return 1
}

# ns_usage_turn_covered <nightshift-dir> <identity> — the covered list recorded for one turn.
ns_usage_turn_covered() {
  local file
  file="$(_ns_usage_turns "$1")"
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  awk -F '\t' -v id="$2" '$1 == id { print $4; exit }' "$file"
}

# ns_usage_turn_resolve <nightshift-dir> <label> <mark-number> — the session of <label> that closed
# at <mark-number> takes the turns that ended while it was being worked, and the turns that arrived
# inside its span covering nothing known.
ns_usage_turn_resolve() {
  local file
  file="$(_ns_usage_turns "$1")"
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  awk -F '\t' -v OFS='\t' -v nr="$3" -v open="$(ns_usage_turn_enc "$2")@open" -v entry="$(ns_usage_turn_enc "$2")@$3" -f "$_ns_usage_dir/usage-turn-resolve.awk" "$file" | _ns_usage_turns_replace "$1"
}

# ns_usage_turns_for <nightshift-dir> <label> <mark-number> — the turns covering the session of
# <label> that closed at <mark-number>, one session-data value per line:
# `<identity>/<fields>/<items>`, the identity and each item encoded, the items `;`-joined in the order
# the turn covered them.
ns_usage_turns_for() {
  local file
  file="$(_ns_usage_turns "$1")"
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  awk -F '\t' -v entry="$(ns_usage_turn_enc "$2")@$3" -f "$_ns_usage_dir/usage-turns-for.awk" "$file" | while IFS=$'\t' read -r id fields items; do
    printf '%s/%s/%s\n' "$(ns_usage_turn_enc "$id")" "$fields" "$items"
  done
}

# ns_usage_span_fields <earlier-host-totals> <later-host-totals> [skip-host] [sources] — what moved
# between two marks. An optional list of host/model keys limits which readings supply figures.
ns_usage_span_fields() {
  local earlier="$1" later="$2" skip="${3:-}" sources="${4:-}" entry key now was out=""
  while IFS= read -r entry; do
    [ -n "$entry" ] || continue
    key="${entry%%:*}"
    [ -z "$skip" ] || [ "${key%%/*}" != "$skip" ] || continue
    case "+$sources+" in ++ | *"+$key+"*) ;; *) continue ;; esac
    now="${entry#*:}"
    was="$(printf '%s\n' "$earlier" | tr ';' '\n' | awk -v k="$key" 'index($0, k ":") == 1 { print substr($0, length(k) + 2); exit }')"
    out="$(ns_usage_add "$out" "$(ns_usage_sub "$now" "$was")")"
  done < <(printf '%s\n' "$later" | tr ';' '\n')
  printf '%s' "$out"
}

# ns_usage_generation <nightshift-dir> [shift-id] — the accounting start a checkpoint is keyed to:
# the arm mark's generation, else the shift id, else the arm mark's clock.
ns_usage_generation() {
  local marks generation
  marks="$(_ns_usage_marks "$1")"
  generation="$(head -n1 "$marks" 2>/dev/null | cut -f6)"
  [ -n "$generation" ] || generation="${2:-$(head -n1 "$marks" 2>/dev/null | cut -f1)}"
  printf '%s' "$generation"
}

# ns_usage_last_item <nightshift-dir> — the span between the last two marks: what the item ticked
# second cost, and how long it ran. `<fields>\t<seconds>\t<label>`.
ns_usage_last_item() {
  local file two prev last
  file="$(_ns_usage_marks "$1")"
  [ -f "$file" ] || return 1
  two="$(tail -n2 "$file")"
  [ "$(printf '%s\n' "$two" | grep -c .)" -eq 2 ] || return 1
  prev="$(printf '%s\n' "$two" | head -n1)"
  last="$(printf '%s\n' "$two" | tail -n1)"
  printf '%s\t%s\t%s' \
    "$(ns_usage_sub "$(printf '%s' "$last" | cut -f3)" "$(printf '%s' "$prev" | cut -f3)")" \
    "$(( $(printf '%s' "$last" | cut -f1) - $(printf '%s' "$prev" | cut -f1) ))" \
    "$(printf '%s' "$last" | cut -f2)"
}

# ns_usage_pause <nightshift-dir> <reason> [<epoch>] — a gap the runtime knows was not work,
# starting now or at <epoch> when the gap is found after it began.
#
# A session that ended and was revived, or a shift held at STOP, is wall-clock time nobody spent.
# It is recorded so the duration line can list it, and never subtracted silently: a figure that
# quietly excludes time is a figure nobody can check.
ns_usage_pause() {
  local dir file at="${3:-}"
  case "$at" in '' | *[!0-9]*) at="$(date +%s)" ;; esac
  dir="$(ns_usage_dir "$1")"
  mkdir -p "$dir" 2>/dev/null || return 1
  file="$dir/pauses.tsv"
  printf '%s\t%s\n' "$at" "${2:-paused}" >>"$file" 2>/dev/null || return 1
  file="$dir/pause-open"
  [ ! -L "$file" ] || return 1
  : >"$file" 2>/dev/null || return 1
}

# ns_usage_resume <nightshift-dir> [<epoch>] — work is under way again. Append <epoch>, or the
# current epoch when none is given, to resumes.tsv and remove the open-pause marker. The same
# epoch a second time is one resume. A symlink is not written through.
ns_usage_resume() {
  local dir file at="${2:-}"
  dir="$(ns_usage_dir "$1")"
  [ -d "$dir" ] && [ ! -L "$dir" ] || return 1
  file="$dir/resumes.tsv"
  [ ! -L "$file" ] || return 1
  [ ! -L "$dir/pause-open" ] || return 1
  case "$at" in '' | *[!0-9]*) at="$(date +%s)" ;; esac
  if [ -f "$file" ] && grep -qxF -- "$at" "$file" 2>/dev/null; then
    rm -f "$dir/pause-open" 2>/dev/null || return 1
    return 0
  fi
  printf '%s\n' "$at" >>"$file" 2>/dev/null || return 1
  rm -f "$dir/pause-open" 2>/dev/null || return 1
}

# ns_usage_last_pause <nightshift-dir> — the epoch of the most recent recorded pause, or nothing.
ns_usage_last_pause() {
  local file
  file="$(ns_usage_dir "$1")/pauses.tsv"
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  awk -F '\t' '$1 ~ /^[0-9]+$/ && $1 > m { m = $1 } END { if (m) print m }' "$file"
}

# ns_usage_paused_between <nightshift-dir> <from> <to> — how long was recorded as not-work inside
# one span, and why: `<seconds>\t<reason>`, empty when the runtime knows of no gap.
#
# Only a pause at or after <from> and before <to> counts. Lines that share one epoch are one
# pause, and the first line gives the reason. A counted pause ends at the earliest of the first
# mark after it, the first resume at or after it, the next later pause epoch anywhere in
# pauses.tsv, and <to>. A pause neither a mark nor a resume followed is still open and is left
# out rather than guessed at.
ns_usage_paused_between() {
  local ns="$1" from="$2" to="$3" file line at reason total=0 last_reason="" next end
  local -a epochs=() reasons=()
  local i j n=0 next_pause="" duplicate
  file="$(ns_usage_dir "$ns")/pauses.tsv"
  [ -f "$file" ] && [ ! -L "$file" ] || return 1
  while IFS= read -r line; do
    at="$(printf '%s' "$line" | cut -f1)"
    reason="$(printf '%s' "$line" | cut -f2)"
    case "$at" in '' | *[!0-9]*) continue ;; esac
    duplicate=0
    for ((j = 0; j < n; j++)); do
      if [ "${epochs[$j]}" = "$at" ]; then
        duplicate=1
        break
      fi
    done
    [ "$duplicate" -eq 0 ] || continue
    epochs[n]="$at"
    reasons[n]="$reason"
    n=$((n + 1))
  done <"$file"
  for ((i = 0; i < n; i++)); do
    at="${epochs[$i]}"
    { [ "$at" -ge "$from" ] && [ "$at" -lt "$to" ]; } || continue
    next="$(_ns_usage_resumed_at "$ns" "$at")" || continue
    next_pause=""
    for ((j = 0; j < n; j++)); do
      if [ "${epochs[$j]}" -gt "$at" ]; then
        if [ -z "$next_pause" ] || [ "${epochs[$j]}" -lt "$next_pause" ]; then
          next_pause="${epochs[$j]}"
        fi
      fi
    done
    end="$next"
    if [ -n "$next_pause" ] && [ "$next_pause" -lt "$end" ]; then
      end="$next_pause"
    fi
    [ "$end" -le "$to" ] || end="$to"
    total=$((total + end - at))
    last_reason="${reasons[$i]}"
  done
  [ "$total" -gt 0 ] || return 1
  printf '%s\t%s' "$total" "$last_reason"
}

# ns_usage_pauses_by_reason <nightshift-dir> <from> <to> — the not-work inside one span, one
# `<reason>\t<seconds>` line per reason in the order each was first recorded. Each gap is measured
# exactly as ns_usage_paused_between measures it, so the lines sum to its total.
ns_usage_pauses_by_reason() {
  local file marks bin resumes
  file="$(ns_usage_dir "$1")/pauses.tsv"
  marks="$(_ns_usage_marks "$1")"
  resumes="$(ns_usage_dir "$1")/resumes.tsv"
  [ -f "$file" ] && [ ! -L "$file" ] && [ -f "$marks" ] || return 1
  [ -f "$resumes" ] && [ ! -L "$resumes" ] || resumes=/dev/null
  bin="$(ns_usage_awk_bin)" || return 1
  "$bin" -v from="$2" -v to="$3" -f "$_NS_USAGE_PAUSES_AWK" "$marks" "$resumes" "$file"
}

# _ns_usage_resumed_at <nightshift-dir> <epoch> — when work was next seen after a pause: the earlier
# of the first mark after it and the first resume at or after it. Fails when there is neither.
_ns_usage_resumed_at() {
  local file line at mark="" resume=""
  file="$(_ns_usage_marks "$1")"
  if [ -f "$file" ] && [ ! -L "$file" ]; then
    while IFS= read -r line; do
      at="$(printf '%s' "$line" | cut -f1)"
      case "$at" in '' | *[!0-9]*) continue ;; esac
      if [ "$at" -gt "$2" ]; then
        mark="$at"
        break
      fi
    done <"$file"
  fi
  file="$(ns_usage_dir "$1")/resumes.tsv"
  if [ -f "$file" ] && [ ! -L "$file" ]; then
    while IFS= read -r line; do
      at="$(printf '%s' "$line" | cut -f1)"
      case "$at" in '' | *[!0-9]*) continue ;; esac
      if [ "$at" -ge "$2" ] && { [ -z "$resume" ] || [ "$at" -lt "$resume" ]; }; then
        resume="$at"
      fi
    done <"$file"
  fi
  if [ -z "$mark" ] && [ -z "$resume" ]; then return 1; fi
  if [ -z "$mark" ] || { [ -n "$resume" ] && [ "$resume" -lt "$mark" ]; }; then
    printf '%s' "$resume"
    return 0
  fi
  printf '%s' "$mark"
}

# ns_usage_overlap <host> — the one sentence that says what is already counted inside what, so a
# reader never adds the same tokens twice.
ns_usage_overlap() {
  local sentence
  sentence="$(ns_host_field "$1" USAGE_OVERLAP 2>/dev/null)" || sentence=""
  printf '%s' "${sentence:-Overlap between the dimensions is unknown for this host.}"
}

# ns_usage_dim_label <dimension> — the Tokens table name (spaces, not underscores).
ns_usage_dim_label() {
  case "$1" in
    cache_write) printf 'cache write' ;;
    cache_read) printf 'cache read' ;;
    *) printf '%s' "$1" ;;
  esac
}

# ns_usage_duration <seconds> — a wall-clock span in the words a person reads.
ns_usage_duration() {
  local s="${1:-0}"
  case "$s" in '' | *[!0-9]*) printf 'unavailable'; return 0 ;; esac
  if [ "$s" -lt 60 ]; then printf '%ss' "$s"; return 0; fi
  if [ "$s" -lt 3600 ]; then printf '%sm %ss' "$((s / 60))" "$((s % 60))"; return 0; fi
  printf '%sh %sm' "$((s / 3600))" "$(((s % 3600) / 60))"
}

# ---------------------------------------------------------------------------------------------
# The progress cadence, evaluated by the runtime
#
# `receipts.progressMode` decides when the model should refresh the active item's progress
# paragraph. The model does not evaluate it: `time` needs a clock it would have to keep itself,
# and `tokens` needs a counter it cannot see. The pulse already fires on every tool call, so it
# does the arithmetic against the same marks and the same counter everything else here uses.
#
# The last update is detected mechanically. The pulse hashes the item's receipt file; a changed
# hash means the model refreshed it, and the window restarts. Nothing asks the model to remember
# when it last wrote, and nothing believes it if it says.

# ns_usage_receipt_hash <receipt-file> — a hash of that file, or empty.
ns_usage_receipt_hash() {
  local file="$1"
  [ -f "$file" ] && [ ! -L "$file" ] || return 1
  ns_usage_sum <"$file"
}

# ns_usage_sum — a short stable digest of stdin, from whatever the machine has.
ns_usage_sum() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 2>/dev/null | cut -c1-16
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum 2>/dev/null | cut -c1-16
  else
    cksum 2>/dev/null | tr -d ' ' | cut -c1-16
  fi
}

# ns_usage_window <nightshift-dir> <item-label> <receipt-file> — where the current cadence window
# started, as `<epoch>\t<total-fields>`. The later of the item's own start mark and the last time
# its receipt file changed, so a progress update restarts the window and nothing else does.
ns_usage_window() {
  local ns="$1" label="$2" receipt="$3" file line epoch total hash stamp
  file="$(_ns_usage_marks "$ns")"
  [ -f "$file" ] || return 1
  line="$(tail -n1 "$file")"
  epoch="$(printf '%s' "$line" | cut -f1)"
  total="$(printf '%s' "$line" | cut -f3)"
  hash="$(ns_usage_receipt_hash "$receipt")" || hash=""
  stamp="$(ns_usage_dir "$ns")/window"
  if [ -n "$hash" ]; then
    if [ ! -f "$stamp" ] || [ -L "$stamp" ]; then
      # First sight of this file. Recording what it looks like is not the same as the model
      # having just refreshed it, so the window stays where the item started — otherwise nothing
      # would ever fall due, because every first look would restart the clock.
      mkdir -p "$(ns_usage_dir "$ns")" 2>/dev/null || return 1
      printf '%s\t%s\t%s\n' "${epoch:-0}" "$hash" "$total" >"$stamp" 2>/dev/null || :
    elif [ "$(cut -f2 "$stamp" 2>/dev/null)" != "$hash" ]; then
      # It changed, so the model refreshed it: the window starts again from here.
      printf '%s\t%s\t%s\n' "$(date +%s)" "$hash" "$(ns_usage_total "$ns")" >"$stamp" 2>/dev/null || :
      rm -f "$(ns_layout_path "$ns" receipt-due)" "$(ns_layout_path "$ns" report-due)" 2>/dev/null || :
    fi
  fi
  if [ -f "$stamp" ] && [ ! -L "$stamp" ]; then
    if [ "$(cut -f1 "$stamp" 2>/dev/null)" -gt "${epoch:-0}" ] 2>/dev/null; then
      epoch="$(cut -f1 "$stamp")"
      total="$(cut -f3 "$stamp")"
    fi
  fi
  printf '%s\t%s' "${epoch:-0}" "$total"
}

# ns_usage_progress_due <project-dir> <item-label> — status 0 when the owner's cadence says an
# update is now due. `completion-only` never is; `time` and `tokens` measure against the window;
# `either` is whichever comes first. The cadence is its own setting: a mode that needs a counter
# the owner turned off, or one no host reported, falls back to the time cadence rather than
# quietly never firing.
ns_usage_progress_due() {
  local project="$1" label="$2" ns="$1/.nightshift" mode minutes tokens window epoch base now spent moved
  mode="$(ns_receipts "$project" progressMode)"
  [ -n "$mode" ] || mode="time"
  [ "$mode" != completion-only ] || return 1
  window="$(ns_usage_window "$ns" "$label" "$(ns_receipt_path "$project" "$label")")" || return 1
  epoch="$(printf '%s' "$window" | cut -f1)"
  base="$(printf '%s' "$window" | cut -f2)"
  now="$(date +%s)"
  minutes="$(ns_receipts "$project" progressMinutes)"
  case "$minutes" in '' | *[!0-9]*) minutes=20 ;; esac
  tokens="$(ns_receipts "$project" progressTokens)"
  case "$tokens" in '' | *[!0-9]*) tokens=100000 ;; esac
  case "$mode" in
    time) [ "$((now - epoch))" -ge "$((minutes * 60))" ] && return 0 ;;
    tokens | either)
      spent=""
      [ "$(ns_receipts "$project" usage)" = off ] || spent="$(ns_usage_total "$ns")" || spent=""
      if [ -n "$spent" ]; then
        moved="$(ns_usage_countable "$(ns_usage_sub "$spent" "$base")")"
        [ "$moved" -ge "$tokens" ] && return 0
      elif [ "$mode" = tokens ]; then
        # A token cadence with no counter to read is a time cadence, not a silence.
        [ "$((now - epoch))" -ge "$((minutes * 60))" ] && return 0
      fi
      [ "$mode" = either ] && [ "$((now - epoch))" -ge "$((minutes * 60))" ] && return 0
      ;;
  esac
  return 1
}

# ns_usage_countable <fields> — input plus output, counted once. A token cadence is about how much
# was spent, and the cache and reasoning figures either sit inside those two already or are
# separate readings of the same work; adding them would make the threshold mean something
# different on every host.
ns_usage_countable() {
  local a b
  a="$(ns_usage_field "$1" input)" || a=0
  b="$(ns_usage_field "$1" output)" || b=0
  [ -n "$a" ] || a=0
  [ -n "$b" ] || b=0
  printf '%s' "$((a + b))"
}
