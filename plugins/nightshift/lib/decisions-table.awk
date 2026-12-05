# The rows of a decisions table. Each line read is a path, relative to the folder the program runs in:
# a receipt, a decision file, or a parking lot that still holds bullets. -v page=run lists open
# decisions first, and its links start from inbox/. Otherwise the newest comes first, with the shift
# as a column.

function cell(s) { gsub(/\|/, "\\|", s); return s }

function link(text, path) {
  if (page == "run") path = index(path, "inbox/") == 1 ? substr(path, 7) : "../" path
  gsub(/ /, "%20", path)
  return "[" cell(text) "](" path ")"
}

function add(title, status, item, by, day, path, root,    key, row, shift, i) {
  if (title == "") return
  key = (page == "run" && status == "open" ? 1 : 0) day
  shift = root
  sub(/\/$/, "", shift)
  sub(/.*\//, "", shift)
  if (shift == "" && index(path, "inbox/decisions/") > 0) shift = "live"
  row = "| " link(title, path) " | " (page == "run" ? "" : cell(shift) " | ") cell(status) " | "
  row = row (item != "" && ((root, item) in receipt) ? link(label[root, item], receipt[root, item]) : "")
  row = row " | " cell(by) " | " substr(day, 1, 10) " |"
  for (i = ++rows; i > 1 && order[i - 1] < key; i--) { order[i] = order[i - 1]; table[i] = table[i - 1] }
  order[i] = key
  table[i] = row
}

# One decision file: its header fields, then the title.
function decision(path, root,    line, at, value, fences) {
  split("", value)
  while ((getline line < path) > 0) {
    sub(/\r$/, "", line)
    if (line == "---" && fences < 2) fences++
    else if (fences == 1 && (at = index(line, ":"))) value[substr(line, 1, at - 1)] = substr(line, at + 2)
    else if (fences == 2 && line ~ /^# /) { value["title"] = substr(line, 3); break }
  }
  close(path)
  add(value["title"], value["status"], value["item"], value["by"],
    value["answered"] != "" ? value["answered"] : value["created"], path, root)
}

function bullet(text, path, root, day,    low, at, status) {
  low = tolower(text)
  status = "open"
  if (low ~ / · (fixed|answered|accepted-tradeoff)/) status = "approved"
  if (low ~ / · ignored/) status = "ignored"
  if (low ~ / · rejected-because/) status = "rejected"
  at = index(text, " · ")
  add(at ? substr(text, 1, at - 1) : text, status, "", "", day, path, root)
}

# A parking lot's bullets below its rule. They are dated by the folder they are filed in.
function lot(path, root,    line, n, i, entry, on, day) {
  if (match(path, /[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]/)) day = substr(path, RSTART, 10)
  while ((getline line < path) > 0) {
    sub(/\r$/, "", line)
    if (line ~ /^--- *$/) { n = on = 0 }
    else if (line ~ /^(- )?Filed:/ || line ~ /^ *$/ || line ~ /^#/) on = 0
    else if (line ~ /^ *(- )?(\*\*)?(Default|Rollback):/) continue
    else if (line ~ /^- /) { entry[++n] = substr(line, 3); on = 1 }
    else if (on) { sub(/^ +/, "", line); entry[n] = entry[n] " " line }
  }
  close(path)
  for (i = 1; i <= n; i++) bullet(entry[i], path, root, day)
}

/(^|\/)receipts\// {
  root = $0
  sub(/receipts\/[^\/]*$/, "", root)
  id = $0
  sub(/\.md$/, "", id)
  sub(/.*-/, "", id)
  receipt[root, id] = $0
  if ((getline heading < $0) > 0) { sub(/\r$/, "", heading); sub(/^# /, "", heading) } else heading = id
  close($0)
  label[root, id] = heading
  next
}

{ seen[++paths] = $0 }

END {
  for (p = 1; p <= paths; p++) {
    root = seen[p]
    sub(/(inbox\/)?(decisions\/[^\/]*|parking-lot\.md)$/, "", root)
    if (seen[p] ~ /parking-lot\.md$/) lot(seen[p], root)
    else decision(seen[p], root)
  }
  for (i = 1; i <= rows; i++) print table[i]
}
