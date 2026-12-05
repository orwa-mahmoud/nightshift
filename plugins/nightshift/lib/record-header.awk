# The header of a record file, and the prose after it.
#
# A header is a first line `---`, then field lines, then a line `---`. A field is
# `key: value` or `key:`. The value is everything after the first colon and space.
# op=get prints that value. op=set rewrites the field, or adds it before the closing
# line, and prints the whole file. op=body prints the bytes after the header.
# ended=1 when the file's last byte is a newline, so the rewrite keeps it.
# The key and the value arrive in NS_RECORD_KEY and NS_RECORD_VALUE.

function bare(s,    n) {
  n = length(s)
  if (n > 0 && substr(s, n, 1) == "\r") return substr(s, 1, n - 1)
  return s
}

function cr_suffix(s,    n) {
  n = length(s)
  if (n > 0 && substr(s, n, 1) == "\r") return "\r"
  return ""
}

function is_fence(s) {
  return bare(s) == "---"
}

# length(), not == "", so a 0 in the text is not treated as empty.
function field_key(s,    text, colon, rest) {
  text = bare(s)
  colon = index(text, ":")
  if (colon < 2) return ""
  rest = substr(text, colon + 1)
  if (length(rest) == 0 || substr(rest, 1, 1) == " ") return substr(text, 1, colon - 1)
  return ""
}

function field_value(s,    text, colon, rest) {
  text = bare(s)
  colon = index(text, ":")
  if (colon < 1) return ""
  rest = substr(text, colon + 1)
  if (substr(rest, 1, 1) == " ") return substr(rest, 2)
  return ""
}

function written_line(field, text, cr) {
  if (length(text) == 0) return field ":" cr
  return field ": " text cr
}

function bad_text(text) {
  return index(text, "\n") > 0 || index(text, "\r") > 0
}

function emit_lines(from, to,    i) {
  if (to < from) return
  for (i = from; i <= to; i++) {
    if (i > from) printf "\n"
    printf "%s", line[i]
  }
  if (ended + 0 == 1) printf "\n"
}

BEGIN {
  key = ENVIRON["NS_RECORD_KEY"]
  value = ENVIRON["NS_RECORD_VALUE"]
}

{ line[NR] = $0 }

END {
  count = NR
  close_at = 0
  if (count >= 1 && is_fence(line[1])) {
    for (i = 2; i <= count; i++) {
      if (is_fence(line[i])) { close_at = i; break }
    }
  }
  if (op == "body") {
    if (close_at > 0) emit_lines(close_at + 1, count)
    exit 0
  }
  if (op == "get") {
    if (close_at > 0) {
      for (i = 2; i < close_at; i++) {
        if (field_key(line[i]) == key) { printf "%s", field_value(line[i]); break }
      }
    }
    exit 0
  }
  if (op != "set") exit 2
  if (close_at == 0 || length(key) == 0 || index(key, ":") > 0 || bad_text(key) || bad_text(value)) exit 2
  found = 0
  for (i = 2; i < close_at; i++) {
    if (field_key(line[i]) == key) { found = i; break }
  }
  if (found > 0) {
    line[found] = written_line(key, value, cr_suffix(line[found]))
  } else {
    cr = cr_suffix(line[close_at])
    if (length(cr) == 0 && cr_suffix(line[1]) == "\r") cr = "\r"
    for (i = count; i >= close_at; i--) line[i + 1] = line[i]
    line[close_at] = written_line(key, value, cr)
    count++
  }
  emit_lines(1, count)
  exit 0
}
