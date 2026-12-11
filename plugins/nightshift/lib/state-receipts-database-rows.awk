# state-receipts-database-rows.awk — an item's database.md as rows for the diagram.
#
# -v item=<label>: the item the rows belong to. Reads the Markdown table whose columns are, in this
# order, Database, Table, Change, Column, Type, Detail and References, and prints one row per line:
# item, then those seven cells, separated by tabs. The header row and the separator row are skipped,
# and so is every line that is not a table row.

function trim(s) {
  sub(/^[ \t]+/, "", s)
  sub(/[ \t]+$/, "", s)
  return s
}

{
  line = $0
  sub(/\r$/, "", line)
  if (line !~ /^[ \t]*\|/) next
  sub(/^[ \t]*\|/, "", line)
  sub(/\|[ \t]*$/, "", line)
  n = split(line, cell, "|")
  for (i = 1; i <= 7; i++) {
    v = (i <= n) ? trim(cell[i]) : ""
    gsub(/\t/, " ", v)
    c[i] = v
  }
  if (tolower(c[1]) == "database" && tolower(c[2]) == "table") next
  if (c[1] ~ /^:?-+:?$/) next
  if (c[2] == "") next
  printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n", item, c[1], c[2], c[3], c[4], c[5], c[6], c[7]
}
