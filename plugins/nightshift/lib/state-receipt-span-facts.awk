# Reads one receipt's session rows (shift start end working input output ended [key=value ...]) and
# prints one line, fields separated by the unit separator: the first start, the last end, the models
# that worked the item and who worked it, each list in first-seen order; empty fields when there is
# nothing to say. -v owner names the run whose receipts these are: a session written by another run
# was a helper's, or a reviewer's when that run's name says so.

function pretty(m,    n, p, i, out) {
  if (m !~ /^claude-/) return m
  sub(/^claude-/, "", m)
  sub(/-[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]$/, "", m)
  n = split(m, p, "-")
  out = toupper(substr(p[1], 1, 1)) substr(p[1], 2)
  if (n > 1) {
    out = out " " p[2]
    for (i = 3; i <= n; i++) out = out "." p[i]
  }
  return out
}

{
  if ($2 !~ /^[0-9]+$/ || $3 !~ /^[0-9]+$/) next
  if (first == "" || $2 + 0 < first + 0) first = $2
  if (last == "" || $3 + 0 > last + 0) last = $3
  host = ""
  run = ""
  for (i = 8; i <= NF; i++) {
    if (index($i, "host=") == 1) host = substr($i, 6)
    else if (index($i, "run=") == 1) run = substr($i, 5)
  }
  np = split(host, parts, "+")
  for (j = 1; j <= np; j++) {
    split(parts[j], hm, "/")
    m = hm[2]
    if (m == "" || m == "-" || m == "unknown") continue
    m = pretty(m)
    if (!(m in seenm)) { seenm[m] = 1; models = models (models == "" ? "" : " + ") m }
  }
  h = ""
  if (np > 0) { split(parts[1], hm, "/"); h = hm[1] }
  if (h == "-" || h == "unknown") h = ""
  if (run == "" || run == owner) w = "main worker"
  else if (run ~ /-review-/) w = "reviewer" (h == "" ? "" : " · " h)
  else w = "helper" (h == "" ? "" : " · " h)
  if (!(w in seenw)) { seenw[w] = 1; workers = workers (workers == "" ? "" : ", ") w }
}

END { printf "%s\037%s\037%s\037%s\n", first, last, models, workers }
