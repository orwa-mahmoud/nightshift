#!/usr/bin/env bash
# Generic shell helpers shared by Nightshift hooks and runtime.

# The programs this module runs sit beside it.
_ns_common_dir="${BASH_SOURCE[0]%/*}"
[ "$_ns_common_dir" != "${BASH_SOURCE[0]}" ] || _ns_common_dir=.

# valid_ere <pattern> — true when grep -E accepts the pattern.
# An invalid pattern makes grep exit 2, which reads exactly like "no match" to a plain `if`,
# so a typo in an owner's guard pattern would silently disable the guard.
valid_ere() {
  printf '' | grep -qE "$1" 2>/dev/null
  [ "$?" -le 1 ]
}

# ns_local_time <epoch> [second] — the moment as the person at this machine reads it: local date
# and time with the machine's own UTC offset, `2026-10-08 07:12 (UTC+04:00)`; with `second`, to
# the second. Every time a person reads is written this way. Fields a program reads back keep UTC.
ns_local_time() {
  local e="${1:-}" fmt='%Y-%m-%d %H:%M' stamp z
  case "$e" in '' | *[!0-9]*) return 1 ;; esac
  [ "${2:-}" != second ] || fmt='%Y-%m-%d %H:%M:%S'
  stamp="$(date -r "$e" "+$fmt" 2>/dev/null || date -d "@$e" "+$fmt" 2>/dev/null)" || return 1
  z="$(date -r "$e" +%z 2>/dev/null || date -d "@$e" +%z 2>/dev/null)" || return 1
  case "$z" in [+-][0-9][0-9][0-9][0-9]) ;; *) return 1 ;; esac
  printf '%s (UTC%s:%s)' "$stamp" "${z%??}" "${z#???}"
}

# ns_local_iso <epoch> — the moment as local date and time in the form a Mermaid chart reads,
# `2026-10-08T07:12:05`. Status 1 for an unreadable epoch.
ns_local_iso() {
  case "${1:-}" in '' | *[!0-9]*) return 1 ;; esac
  date -r "$1" '+%Y-%m-%dT%H:%M:%S' 2>/dev/null || date -d "@$1" '+%Y-%m-%dT%H:%M:%S' 2>/dev/null
}

# ns_worker_settle_seconds — how long start-run watches a new background worker before calling it
# started: a CLI that stops at once on a prompt it cannot answer headless has exited by then.
ns_worker_settle_seconds() { printf '5'; }

# ns_local_now [second] — now, as ns_local_time writes it.
ns_local_now() { ns_local_time "$(date +%s)" "${1:-}"; }

# A local timestamp to the second, the form the shift log writes.
ts() { ns_local_now second; }

# One shift-log line. A workspace folder removed before or during the write ends the shift, so the
# line is dropped; any other failure to write is reported.
log_line() {
  local line
  [ -d "$NS" ] || return 0
  line="$(ts) · $1"
  { printf '%s\n' "$line" >>"$LOG"; } 2>/dev/null && return 0
  [ -d "$NS" ] || return 0
  printf '%s\n' "$line" >>"$LOG"
}

ns_mtime() {
  case "$(uname -s)" in
    Darwin) stat -f %m "$1" 2>/dev/null ;;
    *) stat -c %Y "$1" 2>/dev/null ;;
  esac
}

ns_age_days() {
  local m now
  m="$(ns_mtime "$1")" || return 1
  case "$m" in '' | *[!0-9]*) return 1 ;; esac
  now="$(date +%s)"
  printf '%s' "$(((now - m) / 86400))"
}

ns_have_cmd() { command -v "$1" >/dev/null 2>&1; }

# Support-bundle redaction. If a line still looks secret or contains an
# unresolved absolute path, omit it — never guess.
ns_secret_line() {
  printf '%s' "$1" | grep -qiE \
    '(password|passwd|secret|token|api[_-]?key|authorization|bearer|credential)[[:space:]]*[=:]' && return 0
  printf '%s' "$1" | grep -qE '://[^/@[:space:]]+:[^/@[:space:]]+@' && return 0
  printf '%s' "$1" | grep -qiE '[?&](token|key|secret|password|auth|access_token)=' && return 0
  return 1
}

ns_sed_escape() {
  printf '%s' "$1" | sed 's/[][\\.*^$]/\\&/g'
}

# The folder of shipped state templates, fixed when this file is sourced: lib.sh clears its own
# directory variable once every module has loaded.
_NS_TEMPLATES_DIR="${BASH_SOURCE[0]%/*}/../skills/nightshift/references/templates"

# ns_templates_dir — the folder of shipped state templates (punch-list.md, parking-lot.md, …).
ns_templates_dir() {
  printf '%s' "$_NS_TEMPLATES_DIR"
}

# ns_owner_template <template> <workspace> [<run-dir>] — the template's text with
# `$NIGHTSHIFT_WORKSPACE`, `$NS` and, when <run-dir> is given, `$RUN` (the folder of the run the
# file belongs to) replaced by those paths, character for character: a path holding `&`, `|` or a
# backslash is written as it is. Without <run-dir>, `$RUN` is left for whoever places the file in
# a run.
ns_owner_template() {
  local ws="${2%/}"
  NS_TEMPLATE_WS="$ws" NS_TEMPLATE_NS="$ws/.nightshift" NS_TEMPLATE_RUN="${3-}" \
    NS_TEMPLATE_HAS_RUN="${3+1}" awk -f "$_ns_common_dir/common-owner-template.awk" "$1"
}

# ns_tokenize_text <text> <home> <workspace> <work-target>
# Longest prefix wins. Remaining absolute paths make the function return 1 (omit).
ns_tokenize_text() {
  local text="$1" home="$2" workspace="$3" target="$4" out
  out="$text"
  if [ -n "$target" ]; then
    out="$(printf '%s' "$out" | sed "s#$(ns_sed_escape "$target")#\$WORK_TARGET#g")"
  fi
  if [ -n "$workspace" ]; then
    out="$(printf '%s' "$out" | sed "s#$(ns_sed_escape "$workspace")#\$WORKSPACE#g")"
  fi
  if [ -n "$home" ]; then
    out="$(printf '%s' "$out" | sed "s#$(ns_sed_escape "$home")#\$HOME#g")"
  fi
  if printf '%s' "$out" | grep -qE '(^|[[:space:]=])(/|file://)'; then
    return 1
  fi
  printf '%s' "$out"
}

# ns_sanitize_line <text> <home> <workspace> <work-target>
# Prints the tokenized line, or returns 1 to omit.
ns_sanitize_line() {
  local text="$1"
  ns_secret_line "$text" && return 1
  ns_tokenize_text "$text" "$2" "$3" "$4"
}

# ns_payload_session_id <json> — the hook payload's session_id, read with jq when it is installed
# and with sed otherwise. Empty when the payload has none.
ns_payload_session_id() {
  if command -v jq >/dev/null 2>&1; then
    printf '%s' "$1" | jq -r '.session_id // empty' 2>/dev/null || true
  else
    printf '%s' "$1" | sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p'
  fi
}

# ns_conversation_session_id — the id of the conversation a command runs in, from the host's own
# environment: Claude Code gives its Bash tool CLAUDE_CODE_SESSION_ID, the same id its hooks receive
# as session_id. Empty on a host that gives a command no such id.
ns_conversation_session_id() {
  printf '%s' "${CLAUDE_CODE_SESSION_ID:-}"
}

# ns_read_stdin_bounded <seconds> — the hook payload, and never a hung session.
#
# A hook whose stdin is a descriptor that never reaches EOF used to sit in `cat` until something
# killed it: one such hook held a session for five and a half hours with its payload sitting in
# argv the whole time. Cursor (and Claude Code) can also keep the descriptor open and trickle a
# line often enough that `read -t` resets every time — the timeout is per read, not the loop.
# bash `read -t` has also been observed never to return at all on a unix socket whose peer is
# gone, so the bound is a process-level alarm around the read, not a flag that `read` is
# trusted to honor. Perl's SIGALRM is on stock macOS and the Linux runners. Without perl the
# bash loop still honors the wall clock on a pipe; /bin/sleep kills this process if `read`
# itself never returns. The killer is only for the read: it is disarmed before the hook
# continues, so an armed clock-out is not cut off mid-archive.
#
# A terminal is a manual run and carries no payload. Bytes already received when the alarm
# fires are kept. A complete JSON document is the whole payload: Cursor writes it and then
# leaves the descriptor open, and waiting out the alarm holds the end of the turn.
ns_read_stdin_bounded() {
  local seconds="${1:-2}" line buf="" begun left dog=""
  [ ! -t 0 ] || return 0
  case "$seconds" in '' | *[!0-9]*) seconds=2 ;; esac
  if ns_have_cmd perl; then
    NS_STDIN_BOUND="$seconds" perl -e '
      my $seconds = $ENV{NS_STDIN_BOUND};
      $seconds = 2 unless defined $seconds && $seconds =~ /^[0-9]+$/;
      sub json_document_complete {
        my ($s) = @_;
        return 0 unless defined $s && $s =~ /\S/;
        my $i = 0;
        my $n = length $s;
        while ($i < $n && substr($s, $i, 1) =~ /\s/) { $i++ }
        return 0 if $i >= $n;
        my $start = substr($s, $i, 1);
        return 0 unless $start eq "{" || $start eq "[";
        my $depth = 0;
        my $in = 0;
        my $esc = 0;
        for (; $i < $n; $i++) {
          my $c = substr($s, $i, 1);
          if ($in) {
            if ($esc) { $esc = 0; next }
            if ($c eq "\\") { $esc = 1; next }
            if ($c eq "\"") { $in = 0 }
            next;
          }
          if ($c eq "\"") { $in = 1; next }
          if ($c eq "{" || $c eq "[") { $depth++; next }
          if ($c eq "}" || $c eq "]") {
            $depth--;
            return 0 if $depth < 0;
            if ($depth == 0) {
              $i++;
              while ($i < $n && substr($s, $i, 1) =~ /\s/) { $i++ }
              return $i == $n ? 1 : 0;
            }
          }
        }
        return 0;
      }
      my $buf = "";
      eval {
        local $SIG{ALRM} = sub { die "timeout\n" };
        alarm $seconds;
        binmode STDIN;
        while (1) {
          my $n = sysread(STDIN, my $chunk, 8192);
          last if !defined $n || $n == 0;
          $buf .= $chunk;
          last if json_document_complete($buf);
        }
        alarm 0;
      };
      binmode STDOUT;
      print $buf;
    '
    return 0
  fi
  if [ -x /bin/sleep ]; then
    (
      /bin/sleep "$seconds"
      kill -TERM "$$" 2>/dev/null || true
    ) &
    dog=$!
  fi
  begun=$SECONDS
  while :; do
    left=$((seconds - (SECONDS - begun)))
    [ "$left" -gt 0 ] || break
    IFS= read -r -t "$left" line || {
      [ -z "$line" ] || buf="$buf$line"
      break
    }
    buf="$buf$line
"
  done
  if [ -n "$dog" ]; then
    kill "$dog" 2>/dev/null || true
    wait "$dog" 2>/dev/null || true
  fi
  printf '%s' "$buf"
}
