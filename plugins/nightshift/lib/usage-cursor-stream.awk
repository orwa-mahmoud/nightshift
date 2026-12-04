# One Cursor worker's stream-json log.
#
# mode=usage (default) prints model<TAB>fields. fields is empty when the log has no result
# usage: the model still stands, and the caller leaves the tokens unavailable rather than zero.
# The first init event names the model. The last result that carries usage names the tokens.
# mode=text prints the human text, one piece per line, and never the JSON itself.

function json_at(line, key, start,    pos, rel) {
  rel = index(substr(line, start), "\"" key "\"")
  if (rel == 0) return 0
  return start + rel - 1
}

function json_str(line, key,    pos, rest, i, ch, n, out, start) {
  start = 1
  while (start <= length(line)) {
    pos = json_at(line, key, start)
    if (pos == 0) return ""
    rest = substr(line, pos + length(key) + 2)
    i = 1
    while (i <= length(rest) && substr(rest, i, 1) ~ /[ \t]/) i++
    if (substr(rest, i, 1) != ":") { start = pos + 1; continue }
    i++
    while (i <= length(rest) && substr(rest, i, 1) ~ /[ \t]/) i++
    if (substr(rest, i, 1) != "\"") return ""
    i++
    out = ""
    while (i <= length(rest)) {
      ch = substr(rest, i, 1)
      if (ch == "\\") {
        n = substr(rest, i + 1, 1)
        if (n == "n") out = out "\n"
        else if (n == "t") out = out "\t"
        else if (n == "r") out = out "\r"
        else if (n == "\"" || n == "\\" || n == "/") out = out n
        else out = out n
        i += 2
        continue
      }
      if (ch == "\"") return out
      out = out ch
      i++
    }
    return ""
  }
  return ""
}

function json_num(line, key,    pos, rest, i, ch, out, start) {
  start = 1
  while (start <= length(line)) {
    pos = json_at(line, key, start)
    if (pos == 0) return ""
    rest = substr(line, pos + length(key) + 2)
    i = 1
    while (i <= length(rest) && substr(rest, i, 1) ~ /[ \t]/) i++
    if (substr(rest, i, 1) != ":") { start = pos + 1; continue }
    i++
    while (i <= length(rest) && substr(rest, i, 1) ~ /[ \t]/) i++
    out = ""
    while (i <= length(rest)) {
      ch = substr(rest, i, 1)
      if (ch ~ /[0-9]/) { out = out ch; i++; continue }
      break
    }
    if (out == "" || substr(rest, i, 1) == ".") return ""
    return out
  }
  return ""
}

function is_init(line) {
  return index(line, "\"type\":\"init\"") > 0 || index(line, "\"type\": \"init\"") > 0 ||
    index(line, "\"subtype\":\"init\"") > 0 || index(line, "\"subtype\": \"init\"") > 0
}

function is_result(line) {
  return index(line, "\"type\":\"result\"") > 0 || index(line, "\"type\": \"result\"") > 0
}

function add_field(name, key,    n) {
  n = json_num(last, key)
  if (n == "") return
  if (fields != "") fields = fields ","
  fields = fields name "=" n
}

BEGIN { if (mode == "") mode = "usage" }

mode == "text" {
  if ($0 ~ /^[[:space:]]*$/) next
  if ($0 !~ /^[[:space:]]*\{/) { print; next }
  s = json_str($0, "result")
  if (s == "") s = json_str($0, "error")
  if (s == "") s = json_str($0, "message")
  if (s == "") s = json_str($0, "text")
  if (s != "") print s
  next
}

{
  if (model == "" && is_init($0)) model = json_str($0, "model")
  if (is_result($0) && index($0, "\"usage\"") > 0) last = $0
}

END {
  if (mode == "text") exit
  if (model == "" && last == "") exit
  fields = ""
  if (last != "") {
    add_field("input", "inputTokens")
    add_field("cache_write", "cacheWriteTokens")
    add_field("cache_read", "cacheReadTokens")
    add_field("output", "outputTokens")
    add_field("reasoning", "reasoningTokens")
  }
  printf "%s\t%s\n", model, fields
}
