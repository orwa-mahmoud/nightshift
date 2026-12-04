# Reads one receipt's session rows (shift start end working input output ended [key=value ...]) and
# prints one line, fields separated by the unit separator: the first start, the last end, the models
# that worked the item and who worked it, each list in first-seen order; empty fields when there is
# nothing to say. -v owner names the run whose receipts these are: a session written by another run
# was a helper's, or a reviewer's when that run's name says so.
#
# The model is the one that did the work. A coordinator session that only merged or ticked the item,
# when a helper or reviewer also worked it, adds no model. A helper or reviewer whose model was not
# recorded is named by its host.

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

function host_name(field,    parts, hm) {
  if (field == "") return ""
  split(field, parts, "+")
  split(parts[1], hm, "/")
  if (hm[1] == "" || hm[1] == "-" || hm[1] == "unknown") return ""
  return hm[1]
}

$2 ~ /^[0-9]+$/ && $3 ~ /^[0-9]+$/ {
  n++
  if (first == "" || $2 + 0 < first + 0) first = $2
  if (last == "" || $3 + 0 > last + 0) last = $3
  ended[n] = $7
  host[n] = ""
  run[n] = ""
  for (i = 8; i <= NF; i++) {
    if (index($i, "host=") == 1) host[n] = substr($i, 6)
    else if (index($i, "run=") == 1) run[n] = substr($i, 5)
  }
  if (run[n] != "" && run[n] != owner) other = 1
}

END {
  for (i = 1; i <= n; i++) {
    book = (other && ended[i] == "ticked" && (run[i] == "" || run[i] == owner))
    helper = (run[i] != "" && run[i] != owner)
    if (!book && host[i] != "") {
      np = split(host[i], parts, "+")
      for (j = 1; j <= np; j++) {
        split(parts[j], hm, "/")
        m = hm[2]
        h = hm[1]
        if (h == "-" || h == "unknown") h = ""
        if (m != "" && m != "-" && m != "unknown") {
          m = pretty(m)
          if (!(m in seenm)) { seenm[m] = 1; models = models (models == "" ? "" : " + ") m }
        } else if (helper && h != "" && !(h in seenm)) {
          seenm[h] = 1
          models = models (models == "" ? "" : " + ") h
        }
      }
    }
    h = host_name(host[i])
    if (run[i] == "" || run[i] == owner) w = "main worker"
    else if (run[i] ~ /-review-/) w = "reviewer" (h == "" ? "" : " · " h)
    else w = "helper" (h == "" ? "" : " · " h)
    if (!(w in seenw)) { seenw[w] = 1; workers = workers (workers == "" ? "" : ", ") w }
  }
  printf "%s\037%s\037%s\037%s\n", first, last, models, workers
}
