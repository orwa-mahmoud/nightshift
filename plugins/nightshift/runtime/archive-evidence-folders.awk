# Folders a receipt's relative links point into, one name per line, once each.
#
# The scan is the one archive-links.awk uses: inline links and reference definitions, and
# nothing inside a fenced block or a code span. A scheme, a leading slash and a path that
# climbs with ../ are not beside the receipt. A fragment and a title are not part of the path.
# The first path segment is the folder; a bare name is that folder when it has no slash.
BEGIN { fence = 0 }

function consider(target,   path, hash, end, slash, folder) {
  hash = index(target, "#")
  if (hash > 0) path = substr(target, 1, hash - 1)
  else path = target
  sub(/^[[:space:]]+/, "", path)
  sub(/[[:space:]]+$/, "", path)
  if (substr(path, 1, 1) == "<") {
    end = index(path, ">")
    if (end > 2) path = substr(path, 2, end - 2)
  } else if (match(path, /[[:space:]]/)) {
    path = substr(path, 1, RSTART - 1)
  }
  if (path == "") return
  if (path ~ /^[A-Za-z][A-Za-z0-9+.-]*:/) return
  if (path ~ /^\//) return
  while (substr(path, 1, 2) == "./") path = substr(path, 3)
  if (path == "" || path ~ /(^|\/)\.\.(\/|$)/) return
  slash = index(path, "/")
  if (slash == 1) return
  if (slash > 1) folder = substr(path, 1, slash - 1)
  else folder = path
  if (folder == "" || folder ~ /^\./) return
  if (folder in seen) return
  seen[folder] = 1
  print folder
}

function scan(line,   i, len, ch, tick, depth, stop, target) {
  len = length(line)
  i = 1
  while (i <= len) {
    ch = substr(line, i, 1)
    if (ch == "`") {
      tick = i + 1
      while (tick <= len && substr(line, tick, 1) != "`") tick++
      i = tick + 1
      continue
    }
    if (ch == "]" && substr(line, i + 1, 1) == "(") {
      depth = 1
      stop = i + 2
      while (stop <= len && depth > 0) {
        if (substr(line, stop, 1) == "(") depth++
        else if (substr(line, stop, 1) == ")") depth--
        if (depth == 0) break
        stop++
      }
      if (depth == 0) {
        target = substr(line, i + 2, stop - i - 2)
        consider(target)
        i = stop + 1
        continue
      }
    }
    i++
  }
}

{
  if ($0 ~ /^[[:space:]]*(```|~~~)/) {
    fence = !fence
    next
  }
  if (fence) next
  if ($0 ~ /^[[:space:]]*\[[^]]*\]:[[:space:]]*[^[:space:]]/) {
    rest = $0
    sub(/^[[:space:]]*\[[^]]*\]:[[:space:]]*/, "", rest)
    if (match(rest, /[[:space:]]/)) rest = substr(rest, 1, RSTART - 1)
    consider(rest)
    next
  }
  scan($0)
}
