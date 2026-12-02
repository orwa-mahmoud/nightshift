# Draws the timeline that opens a receipts index from one line per worked item, fields separated by
# the unit separator: label, first start, last end, models, tokens in, tokens out (already scaled),
# and the start and end again as local date and time (YYYY-MM-DDTHH:MM:SS), which the chart plots.
# Prints a Mermaid gantt chart with one bar per item, how long the items took against how long they
# would have taken one after another, which items ran side by side, and what "in" counts. Prints
# nothing when no item has a span.

function dur(s) {
  if (s < 60) return s "s"
  if (s < 3600) return int(s / 60) "m " (s % 60) "s"
  return int(s / 3600) "h " int((s % 3600) / 60) "m"
}

function short(label,    t, n, w, i, out) {
  t = label
  sub(/^[A-Za-z]*[0-9]+\.[ ]+/, "", t)
  gsub(/[:;#]/, "", t)
  n = split(t, w, " ")
  out = ""
  for (i = 1; i <= n && i <= 5; i++) out = out (out == "" ? "" : " ") w[i]
  sub(/[.,]+$/, "", out)
  return out
}

BEGIN { FS = "\037" }

$2 ~ /^[0-9]+$/ && $3 ~ /^[0-9]+$/ {
  k++
  title[k] = short($1)
  s[k] = $2 + 0
  e[k] = $3 + 0
  if (e[k] <= s[k]) e[k] = s[k] + 60
  si[k] = $7
  ei[k] = $8
  if ($3 + 0 <= $2 + 0) ei[k] = $7
  bar = title[k]
  if ($4 != "") bar = bar " · " $4
  if ($5 != "" && $5 != "0") bar = bar " · " $5 " in"
  if ($6 != "" && $6 != "0") bar = bar " · " $6 " out"
  bars[k] = bar
}

END {
  if (k == 0) exit
  print "```mermaid"
  print "gantt"
  print "  dateFormat YYYY-MM-DDTHH:mm:ss"
  print "  axisFormat %H:%M"
  # A bar shorter than a minute is drawn a minute long, so it stays visible.
  for (i = 1; i <= k; i++) printf "  %s :t%d, %s, %s\n", bars[i], i, si[i], (ei[i] == si[i] ? "1m" : ei[i])
  print "```"
  print ""
  # How long the items took: the time any of them was being worked. One after another: every span
  # added up.
  for (i = 1; i <= k; i++) { order[i] = i; total += e[i] - s[i] }
  for (i = 2; i <= k; i++) {
    v = order[i]
    for (j = i - 1; j >= 1 && s[order[j]] > s[v]; j--) order[j + 1] = order[j]
    order[j + 1] = v
  }
  cs = s[order[1]]; ce = e[order[1]]; took = 0
  for (i = 2; i <= k; i++) {
    v = order[i]
    if (s[v] <= ce) { if (e[v] > ce) ce = e[v] }
    else { took += ce - cs; cs = s[v]; ce = e[v] }
  }
  took += ce - cs
  printf "Took %s. One after another it would have taken %s.\n", dur(took), dur(total)
  side = ""
  for (i = 1; i <= k; i++)
    for (j = i + 1; j <= k; j++)
      if (s[i] < e[j] && s[j] < e[i]) side = side (side == "" ? "" : "; ") title[i] " and " title[j]
  if (side != "") printf "Side by side: %s.\n", side
  print "In includes cached context re-read on every turn."
  print ""
}
