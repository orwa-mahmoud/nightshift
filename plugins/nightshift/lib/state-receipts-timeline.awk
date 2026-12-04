# Draws the timeline that opens a receipts index from one line per worked item, fields separated by
# the unit separator: label, first start, last end, models, tokens in, tokens out (already scaled),
# and the start and end again as local date and time (YYYY-MM-DDTHH:MM:SS), which the chart plots.
# Prints a Mermaid gantt chart with one bar per item, then a unit-separator line, then one summary:
# how long the items took against how long they would have taken one after another, and, when more
# than one ran at once, the most that did. The index prints the table between the chart and that
# summary. Prints nothing when no item has a span.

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
  # added up. The most at once is how many spans cover one item's start; an item that ends as the
  # next begins does not count.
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
  peak = 1
  for (i = 1; i <= k; i++) {
    c = 0
    for (j = 1; j <= k; j++) if (s[j] <= s[i] && e[j] > s[i]) c++
    if (c > peak) peak = c
  }
  # The unit separator is not part of the page. The index puts the table between the two parts.
  printf "\034\n"
  printf "Took %s. One after another it would have taken %s.", dur(took), dur(total)
  if (peak > 1) printf " At most %d at once.", peak
  printf "\n"
  print "In includes cached context re-read on every turn."
}
