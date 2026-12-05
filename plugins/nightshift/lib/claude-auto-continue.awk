# The tail of a Claude Code transcript: is automatic continue still waiting out a usage limit,
# or has it given up, used its three continuations, or never started?
#
# One line: decision<TAB>reason<TAB>reset
#   decision  wait | revive
#   reason    waiting | gave-up | cap | none
#   reset     the last resetsAt, resets_at or resetsAtSeconds in the tail, epoch seconds, or 0
#
# A later line replaces an earlier one. "Continuing automatically" with "Esc to cancel",
# "set to continue automatically", "Continuing shortly" and "when it resets" are the wait.
# "Continuing automatically" without that, "continuing now" and "continuing your task" are one
# continuation. Cancelled, turned off, stopped, or "will not resume on its own" has given up.
# Three continuations and no wait still open is the cap. The caller applies the reset time
# and the session's autoContinueAtUsageLimit setting.

function take_reset(line,    tag, n, i) {
  n = 0
  tag = line
  while (match(tag, /"(resetsAtSeconds|resetsAt|resets_at)"[[:space:]]*:[[:space:]]*[0-9]+/)) {
    i = substr(tag, RSTART, RLENGTH)
    sub(/^.*:[[:space:]]*/, "", i)
    n = i + 0
    tag = substr(tag, RSTART + RLENGTH)
  }
  if (n > 100000000000) n = int(n / 1000)
  if (n > 0) reset = n
}

{
  take_reset($0)
  if ($0 ~ /Automatic continue cancelled/ ||
      $0 ~ /Automatic continue was turned off/ ||
      $0 ~ /Automatic continue stopped/ ||
      $0 ~ /Automatic continue did not run/ ||
      $0 ~ /will not resume on its own/) {
    gave_up = 1
    waiting = 0
    next
  }
  if ($0 ~ /Continuing shortly/ ||
      $0 ~ /set to continue automatically/ ||
      $0 ~ /when it resets/ ||
      ($0 ~ /Continuing automatically/ && $0 ~ /Esc to cancel/)) {
    waiting = 1
    gave_up = 0
    next
  }
  if ($0 ~ /Continuing automatically/ ||
      $0 ~ /continuing now/ ||
      $0 ~ /continuing your task/) {
    fires++
    waiting = 0
    gave_up = 0
  }
}

END {
  reason = "none"
  decision = "revive"
  if (gave_up) reason = "gave-up"
  else if (fires >= 3 && !waiting) reason = "cap"
  else if (waiting) {
    reason = "waiting"
    decision = "wait"
  }
  printf "%s\t%s\t%d\n", decision, reason, reset + 0
}
