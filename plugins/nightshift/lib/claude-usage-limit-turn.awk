# Reads the tail of a Claude Code transcript and answers whether the conversation's turn ended at a
# usage limit with nothing continuing it since.
#
# Claude Code marks the limit with a meta note of its own ("Usage limit reached; a short grace
# allowance remains ..."), and overrides a Stop hook that kept blocking with a system line ("A hook
# blocked the turn from ending ..."). The model's own replies and the Stop hook's feedback come
# after the note and do not count. A real prompt afterwards (the owner typing) or any other meta
# prompt (Claude Code continuing the task after the reset) means somebody acted, and clears it.
#
#   -v mode=note    the limit note alone (the clock-out gate)
#   -v mode=ended   the limit note or the override (the watchman)
#
# Exit 0 yes, 1 no.

/[^\\]"type"[[:space:]]*:[[:space:]]*"user"/ {
  if (/[^\\]"isMeta"[[:space:]]*:[[:space:]]*true/) {
    if (/Usage limit reached/) mark = 2
    else if (!/Stop hook feedback/) mark = 0
    next
  }
  if (/[^\\]"tool_use_id"/) next
  mark = 0
  next
}

/[^\\]"type"[[:space:]]*:[[:space:]]*"system"/ && /A hook blocked the turn from ending/ {
  if (mark == 0) mark = 1
}

END { exit (mark == 2 || (mode == "ended" && mark == 1)) ? 0 : 1 }
