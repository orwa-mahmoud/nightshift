# The parking lot and the snag log, read entry by entry: the text half of Archive's filing and of
# Doctor's inbox check. lib/Nightshift.psm1 Get-NSInboxBlocks is the PowerShell twin.
#
# An entry is a top-level `- ` bullet with its wrapped lines, its indented lines and any `Default:`
# or `Rollback:` line, blank lines between them included. An unindented line after a blank line
# ends it, and so does a heading, a `---` rule, a `Filed:` pointer or the `(empty)` placeholder.
# Any other text is a paragraph, which Archive never files. The morning receipt reads the parking
# lot's bullets and paragraphs the same way.
#
#   op=file    prints the file less each entry that carries a disposition, and appends those
#              entries to the file named by -v filed. -v dispositions is the alternation Archive
#              files (NS_REVIEW_DISPOSITIONS); a disposition follows a ` · ` separator.
#   op=lift    the inverse: prints the file less each entry that carries none of those
#              dispositions, and appends the open entries to the file named by -v filed.
#   op=strays  prints <line> TAB <text> for the first line of each paragraph below the first `---`
#              rule, or anywhere in a file that has none.
#   op=open    prints the first line of each entry that carries none of -v dispositions, below the
#              first `---` rule, or anywhere in a file that has none: the open plans, decisions and
#              snags.
#   op=openlines  the same entries as <line> TAB <first line>.
#   op=keys    prints the key of every entry, one per line, below the first `---` rule, or
#              anywhere in a file that has none. The key is the entry's first line without the
#              leading `- `, cut at the first ` · `, with surrounding spaces trimmed. A disposition
#              or an answer appended later does not change it.
#   op=waiting prints the key of each entry still waiting for the owner, below the first `---`
#              rule, or anywhere in a file that has none: an entry that carries none of
#              -v dispositions and whose text, its wrapped lines joined as for a disposition,
#              holds a ` · ` separator followed by -v marker (NS_ASK_OWNER_WAITING). A trailing
#              carriage return is not part of the key.

# A line break and the indentation after it read as one space, so a disposition that starts the next
# wrapped line still follows its separator.
function handled(s,    t) {
  # `*` files every entry. A finished run keeps nothing live, so an entry with no
  # disposition goes with the ones that have one.
  if (dispositions == "*") return s ~ /[^[:space:]]/
  t = s
  gsub(/[ \t]*\r?\n[ \t]*/, " ", t)
  return tolower(t) ~ (" · (" dispositions ")")
}

function marked(s,    t) {
  t = s
  gsub(/[ \t]*\r?\n[ \t]*/, " ", t)
  return index(tolower(t), " · " tolower(marker)) > 0
}

function entry_key(s,    first, cut) {
  first = s
  sub(/\n.*/, "", first)
  sub(/^- /, "", first)
  cut = index(first, " · ")
  if (cut > 0) first = substr(first, 1, cut - 1)
  sub(/^ +/, "", first)
  sub(/ +$/, "", first)
  return first
}

function flush() {
  if (buf != "" && op == "keys") {
    key = entry_key(buf)
    if (key != "") {
      m++
      openat[m] = start
      opened[m] = key
    }
  }
  if (buf != "" && op == "waiting" && !handled(buf) && marked(buf)) {
    key = entry_key(buf)
    sub(/\r$/, "", key)
    sub(/ +$/, "", key)
    if (key != "") {
      m++
      openat[m] = start
      opened[m] = key
    }
  }
  if (buf != "" && op == "file") {
    if (handled(buf)) printf "%s\n", buf >>filed
    else printf "%s\n", buf
  }
  if (buf != "" && op == "lift") {
    if (handled(buf)) printf "%s\n", buf
    else printf "%s\n", buf >>filed
  }
  if (buf != "" && (op == "open" || op == "openlines") && !handled(buf)) {
    first = buf
    sub(/\n.*/, "", first)
    m++
    openat[m] = start
    opened[m] = first
  }
  buf = ""
  blank = 0
}

function keep(line) {
  if (op == "file" || op == "lift") print line
}

{
  t = $0
  gsub(/[[:cntrl:]]/, " ", t)
  sub(/ +$/, "", t)
}

t == "" {
  if (buf != "") {
    buf = buf "\n" $0
    blank = 1
  } else {
    keep($0)
  }
  para = 0
  next
}

t ~ /^--- *$/ {
  flush()
  para = 0
  keep($0)
  if (!rule) rule = FNR
  next
}

t ~ /^#/ || t ~ /^(- )?Filed:/ || t ~ /^\(empty/ {
  flush()
  para = 0
  keep($0)
  next
}

buf != "" && t ~ /^ *(- )?(\*\*)?(Default|Rollback):/ {
  buf = buf "\n" $0
  blank = 0
  next
}

t ~ /^- / {
  flush()
  start = FNR
  buf = $0
  para = 0
  next
}

buf != "" && (!blank || t ~ /^ /) {
  buf = buf "\n" $0
  blank = 0
  next
}

{
  flush()
  keep($0)
  if (!para) {
    n++
    at[n] = FNR
    text[n] = t
  }
  para = 1
}

END {
  flush()
  if (op == "open") {
    for (i = 1; i <= m; i++) {
      if (!rule || openat[i] > rule) print opened[i]
    }
  }
  if (op == "openlines") {
    for (i = 1; i <= m; i++) {
      if (!rule || openat[i] > rule) printf "%d\t%s\n", openat[i], opened[i]
    }
  }
  if (op == "keys" || op == "waiting") {
    for (i = 1; i <= m; i++) {
      if (!rule || openat[i] > rule) print opened[i]
    }
  }
  if (op == "strays") {
    for (i = 1; i <= n; i++) {
      if (!rule || at[i] > rule) printf "%d\t%s\n", at[i], text[i]
    }
  }
}
