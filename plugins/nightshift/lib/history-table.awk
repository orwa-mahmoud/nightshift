# The history index with its table of shifts: one row per `## ` entry, newest first, between the
# nightshift:history markers above the first entry. A field an entry does not record reads
# unavailable. `## Condensed history` is not a shift. Every other line is printed as it is.

function text(s) { sub(/\r$/, "", s); return s }
function cell(s) { if (s == "") return "unavailable"; gsub(/\|/, "\\|", s); return s }

# GitHub's link to a heading: lower case, punctuation dropped, each space a hyphen.
function anchor(s) {
  s = tolower(s)
  gsub(/—|–|·|→|…/, "", s)
  gsub(/[][!"#$%&'()*+,.\/:;<=>?@\\^`{|}~]/, "", s)
  gsub(/ /, "-", s)
  return (used[s]++ ? s "-" (used[s] - 1) : s)
}

# The entry's short title: its heading after the folder or shift id it opens with.
function title(s,    i) { i = index(s, " — "); return i ? substr(s, i + length(" — ")) : s }

function keep(    day, row, i) {
  if (head == "") return
  day = value["duration"]
  if (!match(day, /[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]/)) {
    day = head
    match(day, /[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]/)
  }
  day = RSTART ? substr(day, RSTART, 10) : ""
  row = sprintf("| %s | [%s](#%s) | %s | %s | %s |", cell(day), cell(title(head)), anchor(head),
    cell(value["usage"]), cell(value["outcome"]), cell(value["ending"]))
  # A later entry of the same day comes first.
  for (i = ++rows; i > 1 && date[i - 1] <= day; i--) { date[i] = date[i - 1]; table[i] = table[i - 1] }
  date[i] = day
  table[i] = row
  head = ""
}

text($0) == "<!-- nightshift:history -->" { old = 1; next }
old == 1 { if (text($0) == "<!-- /nightshift:history -->") old = 2; next }
old == 2 { old = 0; if (text($0) == "") next }

{
  line = text($0)
  if (line ~ /^## /) {
    keep()
    split("", value)
    if (!first) first = n + 1
    if (line !~ /^## Condensed history *$/) head = substr(line, 4)
  } else if (head != "" && match(line, /^(duration|usage|outcome|ending): */)) {
    name = substr(line, 1, index(line, ":") - 1)
    if (!(name in value)) value[name] = substr(line, RLENGTH + 1)
  }
  page[++n] = $0
}

END {
  keep()
  for (i = 1; i <= n; i++) {
    if (i == first && rows) {
      print "<!-- nightshift:history -->"
      print "| Date | Shift | Time and tokens | Outcome | Ending |"
      print "| --- | --- | --- | --- | --- |"
      for (j = 1; j <= rows; j++) print table[j]
      print "<!-- /nightshift:history -->\n"
    }
    print page[i]
  }
}
