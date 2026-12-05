# One or more session host fields, as a person reads them.
#
# Each input line is `host/model+host/model<TAB>effort`. The effort is the one the
# launch recorded for that session. A missing model or effort reads unavailable.
# A model id is never parsed for an effort: `grok-4.7-xhigh` with no recorded
# effort is `cursor · grok-4.7-xhigh · unavailable`, not a guessed `xhigh`.
# Lines join with `, `; hosts inside one line join with ` + `.

function piece(entry, effort,   n, h, m, e) {
  n = index(entry, "/")
  h = n ? substr(entry, 1, n - 1) : entry
  m = n ? substr(entry, n + 1) : ""
  if (m == "" || m == "-") m = "unavailable"
  e = effort
  if (e == "") e = "unavailable"
  return h " · " m " · " e
}

{
  sub(/\r$/, "")
  sub(/\n$/, "")
  if ($0 == "") next
  ntab = index($0, "\t")
  if (ntab) {
    effort = substr($0, ntab + 1)
    field = substr($0, 1, ntab - 1)
  } else {
    effort = ""
    field = $0
  }
  n = split(field, parts, "+")
  built = ""
  for (i = 1; i <= n; i++) {
    if (parts[i] == "") continue
    p = piece(parts[i], effort)
    built = built (built == "" ? "" : " + ") p
  }
  if (built == "") next
  out = out (out == "" ? "" : ", ") built
}

END { printf "%s", out }
