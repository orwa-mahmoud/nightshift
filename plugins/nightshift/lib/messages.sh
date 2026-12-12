#!/usr/bin/env bash
# Messages between the owner and a running shift.
#
# Each run keeps one file, inbox/messages.md, that both sides append to and nobody rewrites: the
# owner's questions and answers under `## Owner · <time>`, the worker's replies under
# `## Worker · <time>`. The pulse shows the worker what the owner added since it last looked, at its
# next tool call; the owner reads the worker's reply in the same file. The text between headings is
# kept exactly as written.

# The programs this module runs sit beside it.
_ns_messages_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_messages_dir" != "${BASH_SOURCE[0]}" ] || _ns_messages_dir=.

NS_MESSAGE_OWNER='## Owner · '
NS_MESSAGE_WORKER='## Worker · '

# ns_message_append <state-dir> <Owner|Worker> <text> — one message, appended with the local time.
ns_message_append() {
  local ns="$1" who="$2" text="$3" file header
  case "$who" in
    Owner) header="$NS_MESSAGE_OWNER" ;;
    Worker) header="$NS_MESSAGE_WORKER" ;;
    *) printf 'messages: author must be Owner or Worker, not %s\n' "$who" >&2; return 2 ;;
  esac
  ns_layout_set file "$ns" messages || {
    printf 'messages: this layout keeps no messages file\n' >&2
    return 1
  }
  if [ -L "$file" ]; then
    printf 'messages: %s is a symlink; not writing through it\n' "$file" >&2
    return 1
  fi
  mkdir -p "${file%/*}" || return 1
  if [ ! -s "$file" ]; then
    printf '# Messages\n' >>"$file" || return 1
  fi
  # One write, so a pulse reading at the same moment sees the whole message or none of it.
  printf '\n%s%s\n\n%s\n' "$header" "$(ns_local_now second)" "$text" >>"$file"
}

# ns_message_unseen <state-dir> — the owner's messages added since the last call, each with its
# heading, and marks them seen. The worker's own replies are never shown back to it. A file that got
# shorter (the owner edited it) shows nothing until it grows again.
ns_message_unseen() {
  local ns="$1" file seen size off
  ns_layout_set file "$ns" messages || return 0
  ns_layout_set seen "$ns" messages-seen || return 0
  [ -f "$file" ] && [ ! -L "$file" ] || return 0
  size="$(wc -c <"$file" | tr -d '[:space:]')"
  off=0
  if [ -f "$seen" ] && [ ! -L "$seen" ]; then
    IFS= read -r off <"$seen" || :
  fi
  case "$off" in '' | *[!0-9]*) off=0 ;; esac
  [ "$size" -gt "$off" ] || {
    [ "$size" -eq "$off" ] || ns_message_mark_seen "$seen" "$size"
    return 0
  }
  # Exactly the bytes up to the size sampled above: a message appended after that sample is shown
  # by the next call, once, and not by this one as well.
  tail -c "+$((off + 1))" "$file" | head -c "$((size - off))" | NS_OWNER="$NS_MESSAGE_OWNER" NS_WORKER="$NS_MESSAGE_WORKER" awk -f "$_ns_messages_dir/messages-message-unseen.awk"
  ns_message_mark_seen "$seen" "$size"
}

# ns_message_mark_seen <seen-file> <bytes> — how far into the messages file the worker has been shown.
ns_message_mark_seen() {
  local seen="$1" tmp
  mkdir -p "${seen%/*}" 2>/dev/null || return 0
  tmp="$seen.tmp.$$"
  if ! { printf '%s\n' "$2" >"$tmp" && mv -f "$tmp" "$seen"; } 2>/dev/null; then
    rm -f "$tmp"
  fi
}

# ns_message_notice <state-dir> — the pulse's notice for the owner's new messages, empty when none.
ns_message_notice() {
  local text file
  text="$(ns_message_unseen "$1")"
  [ -n "$text" ] || return 0
  ns_layout_set file "$1" messages
  printf 'The owner sent this shift a message in %s:\n\n%s\n\nAnswer each one once, by appending a "%s<time>" block with your answer to that file (skip a message you already answered there), then carry on with the item.' \
    "$file" "$text" "$NS_MESSAGE_WORKER"
}

# ns_ask_owner_enabled <project-dir> — status 0 when the shift asks the owner by phone.
# NIGHTSHIFT_ASK_OWNER of exactly 1 or 0 overrides the file for the session; in the file only a
# JSON true in askOwner.enabled turns it on, so a missing block or any other value is off.
ns_ask_owner_enabled() {
  local f row=""
  case "${NIGHTSHIFT_ASK_OWNER:-}" in
    1) return 0 ;;
    0) return 1 ;;
  esac
  ns_layout_set f "$1/.nightshift" rules
  [ -f "$f" ] || return 1
  ns_rules_load "$f" && row="$(_ns_rules_row askOwner enabled "")" || return 1
  [ "$row" = "b${_NS_RULES_TAB}true" ]
}

# ns_ask_owner_wait <project-dir> — whole minutes the shift waits for a reply, always 1 or more.
# NIGHTSHIFT_ASK_OWNER_WAIT when it is a whole number above 0, else askOwner.waitMinutes when it
# is one, else 10.
ns_ask_owner_wait() {
  local f raw="${NIGHTSHIFT_ASK_OWNER_WAIT:-}"
  if _ns_ask_owner_minutes "$raw"; then printf '%s' "$((10#$raw))"; return 0; fi
  raw=""
  ns_layout_set f "$1/.nightshift" rules
  if [ -f "$f" ] && ns_rules_load "$f" && raw="$(_ns_rules_row askOwner waitMinutes "")"; then
    case "$raw" in
      "n$_NS_RULES_TAB"*) raw="${raw#*"$_NS_RULES_TAB"}" ;;
      *) raw="" ;;
    esac
  fi
  if _ns_ask_owner_minutes "$raw"; then printf '%s' "$((10#$raw))"; else printf '10'; fi
}

# _ns_ask_owner_minutes <text> — status 0 when the text is a whole number above 0.
_ns_ask_owner_minutes() {
  case "$1" in
    '' | *[!0-9]*) return 1 ;;
  esac
  [ "$((10#$1))" -gt 0 ] 2>/dev/null
}

# The marker a parking-lot entry carries while the shift waits for the owner's reply, after a ` · `
# separator. The one copy of it in the Bash runtime.
NS_ASK_OWNER_WAITING='waiting for owner'

# ns_ask_owner_notice <state-dir> <project-dir> — the pulse's notice for each parking-lot entry that
# has waited for the owner's reply for the whole wait, one line each, once per entry. Nothing on a
# site that is not armed, under a stop-work order, with askOwner off, or in a helper run, which
# shares its parent's parking lot. Always status 0: the pulse never fails a tool call.
#
# The ask-owner-seen file holds one line per waiting entry, `<first-seen epoch> TAB <waiting|told>
# TAB <question>`, the question being the entry's key (ns_inbox_keys) and last so a tab in it
# survives. The clock starts at the pulse that first sees the marker; a line goes once the marker
# does, so a reworded question starts a fresh wait.
ns_ask_owner_notice() {
  local ns="$1" project="$2" f lot armed stop
  ns_layout_set armed "$ns" armed || return 0
  [ -f "$armed" ] || return 0
  ns_layout_set stop "$ns" stop || return 0
  [ ! -e "$stop" ] && [ ! -L "$stop" ] || return 0
  if ns_layout_helper_field "$ns" "${NIGHTSHIFT_RUN-}" parent >/dev/null 2>&1; then return 0; fi
  ns_ask_owner_enabled "$project" || return 0
  ns_layout_set f "$ns" ask-owner-seen || return 0
  ns_parking_entries lot "$ns" || return 0
  ns_lock "$ns" || return 0
  _ns_ask_owner_tick "$f" "$lot" "$(ns_ask_owner_wait "$project")" 2>/dev/null || :
  ns_unlock "$ns"
  return 0
}

# _ns_ask_owner_tick <seen-file> <parking-lot> <wait-minutes> — the work of ns_ask_owner_notice,
# under the site lock.
_ns_ask_owner_tick() {
  local f="$1" lot="$2" wait="$3" now questions q line t s rest kept="" out="" tmp unit=minutes
  [ ! -L "$f" ] || return 0
  questions=""
  if [ -f "$lot" ] && [ ! -L "$lot" ]; then
    questions="$(awk -v op=waiting -v marker="$NS_ASK_OWNER_WAITING" -v dispositions="$NS_REVIEW_DISPOSITIONS" \
      -f "$_NS_INBOX_AWK" "$lot")" || questions=""
  fi
  if [ -z "$questions" ]; then
    [ -e "$f" ] && rm -f "$f"
    return 0
  fi
  mkdir -p "${f%/*}" || return 0
  tmp="$f.tmp.$$"
  now="$(date +%s)"
  [ "$wait" -eq 1 ] 2>/dev/null && unit=minute
  while IFS= read -r q; do
    [ -n "$q" ] || continue
    # De-duplicated: the same question twice is one timer.
    case "$kept" in *$'\n'"$q"$'\n'*) continue ;; esac
    kept="$kept"$'\n'"$q"$'\n'
    t="" s=waiting
    if [ -f "$f" ]; then
      while IFS= read -r line || [ -n "$line" ]; do
        case "$line" in *$'\t'*$'\t'*) ;; *) continue ;; esac
        rest="${line#*$'\t'}"
        [ "${rest#*$'\t'}" = "$q" ] || continue
        t="${line%%$'\t'*}"
        s="${rest%%$'\t'*}"
        break
      done <"$f"
    fi
    case "$t" in '' | *[!0-9]*) t="$now" s=waiting ;; esac
    [ "$s" = told ] || s=waiting
    if [ "$s" = waiting ] && [ $((now - 10#$t)) -ge $((wait * 60)) ]; then
      out="${out:+$out
}No reply from the owner on '$q' after $wait $unit. Apply your default and close the entry with the no-reply note."
      s=told
    fi
    printf '%s\t%s\t%s\n' "$t" "$s" "$q"
  done <<<"$questions" >"$tmp" || { rm -f "$tmp"; return 0; }
  # Written beside the file and moved into place, so a crash leaves the old file or the new one.
  mv -f "$tmp" "$f" || { rm -f "$tmp"; return 0; }
  printf '%s' "$out"
}
