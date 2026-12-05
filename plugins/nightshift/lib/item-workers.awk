# Worker, Review and Fallback bullets.
# Default: print role, host, model, effort for each entry. The first Worker and the first
# Review win; every Fallback entry is kept, in order. mode=next reads
#   --item / parse lines / --contract / parse lines / --rules / compact JSON
# and prints the first fallback entry not named in -v tried (host, model, effort
# records separated by ;). Item entries, then the contract's, then the JSON.

function strip_word(s) {
  sub(/,$/, "", s)
  return s
}

function emit_choice(role, host, model, effort) {
  print role "\t" host "\t" model "\t" effort
}

function emit_entry(role, raw,    n, i, w, host, model, effort, word) {
  gsub(/^[ \t]+|[ \t]+$/, "", raw)
  gsub(/[ \t]+/, " ", raw)
  if (raw == "") return
  if (tolower(raw) == "none") {
    if (role == "review") emit_choice(role, "none", "", "")
    return
  }
  n = split(raw, w, " ")
  host = tolower(strip_word(w[1]))
  if (host !~ /^[a-z][a-z0-9-]*$/) return
  model = ""
  effort = ""
  i = 2
  while (i <= n) {
    word = strip_word(w[i])
    if (word == "model" && i < n) {
      i++
      model = strip_word(w[i])
    } else if (word == "effort" && i < n) {
      i++
      effort = strip_word(w[i])
    }
    i++
  }
  emit_choice(role, host, model, effort)
}

function json_field(obj, key,    mark, p, rest, q) {
  mark = "\"" key "\""
  p = index(obj, mark)
  if (p == 0) return ""
  rest = substr(obj, p + length(mark))
  sub(/^[: \t]*/, "", rest)
  if (substr(rest, 1, 1) != "\"") return ""
  rest = substr(rest, 2)
  q = index(rest, "\"")
  if (q == 0) return ""
  return substr(rest, 1, q - 1)
}

function add_fb(sec, host, model, effort) {
  if (host !~ /^[a-z][a-z0-9-]*$/) return
  if (sec == "item") {
    item_n++
    item_fb[item_n] = host "\t" model "\t" effort
  } else if (sec == "contract") {
    con_n++
    con_fb[con_n] = host "\t" model "\t" effort
  } else {
    rule_n++
    rule_fb[rule_n] = host "\t" model "\t" effort
  }
}

function load_rules(raw,    i, n, c, depth, obj, host) {
  n = length(raw)
  depth = 0
  obj = ""
  for (i = 1; i <= n; i++) {
    c = substr(raw, i, 1)
    if (c == "{") {
      if (depth == 0) obj = ""
      depth++
      obj = obj c
    } else if (c == "}" && depth > 0) {
      obj = obj c
      depth--
      if (depth == 0) {
        host = tolower(json_field(obj, "host"))
        add_fb("rules", host, json_field(obj, "model"), json_field(obj, "effort"))
        obj = ""
      }
    } else if (depth > 0) {
      obj = obj c
    }
  }
}

function norm_triple(raw,    f, n, host, model, effort) {
  n = split(raw, f, "\t")
  host = tolower(f[1])
  model = ""
  effort = ""
  if (n >= 2) model = f[2]
  if (n >= 3) effort = f[3]
  return host "\t" model "\t" effort
}

function already_tried(raw,    i, n, piece, key) {
  key = norm_triple(raw)
  n = split(tried, piece, ";")
  for (i = 1; i <= n; i++) {
    if (piece[i] != "" && norm_triple(piece[i]) == key) return 1
  }
  return 0
}

function walk(name, count,    i, picked) {
  for (i = 1; i <= count; i++) {
    if (name == "item") picked = item_fb[i]
    else if (name == "contract") picked = con_fb[i]
    else picked = rule_fb[i]
    if (already_tried(picked) == 0) {
      print picked
      return 1
    }
  }
  return 0
}

mode == "next" && $0 == "--item" { sec = "item"; next }
mode == "next" && $0 == "--contract" { sec = "contract"; next }
mode == "next" && $0 == "--rules" { sec = "rules"; next }
mode == "next" && sec == "rules" { rules = rules $0; next }
mode == "next" && (sec == "item" || sec == "contract") && $0 ~ /^fallback\t/ {
  n = split($0, f, "\t")
  host = f[2]
  model = ""
  effort = ""
  if (n >= 3) model = f[3]
  if (n >= 4) effort = f[4]
  add_fb(sec, host, model, effort)
  next
}
mode == "next" { next }

{
  line = $0
  sub(/\r$/, "", line)
  if (line !~ /^[ \t]*-[ \t]+/) next
  rest = line
  sub(/^[ \t]*-[ \t]+/, "", rest)
  colon = index(rest, ":")
  if (colon < 2) next
  role = tolower(substr(rest, 1, colon - 1))
  if (role != "worker" && role != "review" && role != "fallback") next
  value = substr(rest, colon + 1)
  if (role == "worker" && have_worker) next
  if (role == "review" && have_review) next
  if (role == "worker") have_worker = 1
  if (role == "review") have_review = 1
  gsub(/[ \t]+[Tt][Hh][Ee][Nn][ \t]+/, ";", value)
  n = split(value, parts, ";")
  for (i = 1; i <= n; i++) emit_entry(role, parts[i])
}

END {
  if (mode != "next") exit
  load_rules(rules)
  if (item_n > 0) {
    if (walk("item", item_n)) exit
  } else if (con_n > 0) {
    if (walk("contract", con_n)) exit
  } else if (rule_n > 0) {
    walk("rules", rule_n)
  }
}
