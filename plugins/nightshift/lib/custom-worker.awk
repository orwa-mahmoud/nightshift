# custom-worker.awk — a custom worker's command line, and the tokens its definition names.
#
#   mode=argv   NS_CUSTOM_TEMPLATE, NS_CUSTOM_PROMPT and NS_CUSTOM_WORKDIR in the
#               environment. Whitespace-separated words, with {prompt} and {workdir}
#               replaced as text. One argument per NUL, never a shell.
#   mode=usage  the worker's log as the file. -v inpath and -v outpath are dotted
#               fields of the last JSON line. Prints input=N,output=N when both are
#               integers. Prints nothing when either is missing: the caller says
#               unavailable, and a missing field is never zero.

function replace_all(s, a, b,    at, out) {
  out = ""
  while ((at = index(s, a)) > 0) {
    out = out substr(s, 1, at - 1) b
    s = substr(s, at + length(a))
  }
  return out s
}

function emit_argv(    t, p, w, n, i, word) {
  t = ENVIRON["NS_CUSTOM_TEMPLATE"]
  p = ENVIRON["NS_CUSTOM_PROMPT"]
  w = ENVIRON["NS_CUSTOM_WORKDIR"]
  n = split(t, words, /[[:space:]]+/)
  for (i = 1; i <= n; i++) {
    if (words[i] == "") {
      continue
    }
    word = replace_all(words[i], "{prompt}", p)
    word = replace_all(word, "{workdir}", w)
    printf "%s%c", word, 0
  }
}

function skip() {
  while (substr(s, i, 1) ~ /[[:space:]]/) {
    i++
  }
}

function parse_str(    c) {
  i++
  while (i <= length(s)) {
    c = substr(s, i, 1)
    if (c == "\"") {
      i++
      return
    }
    if (c == "\\") {
      i += 2
      continue
    }
    i++
  }
}

function parse_num(    start, c, raw) {
  start = i
  while (substr(s, i, 1) ~ /[0-9]/) {
    i++
  }
  c = substr(s, i, 1)
  if (c == "." || c == "e" || c == "E") {
    if (c == ".") {
      i++
    }
    while (substr(s, i, 1) ~ /[0-9]/) {
      i++
    }
    if (substr(s, i, 1) == "e" || substr(s, i, 1) == "E") {
      i++
      if (substr(s, i, 1) == "+" || substr(s, i, 1) == "-") {
        i++
      }
      while (substr(s, i, 1) ~ /[0-9]/) {
        i++
      }
    }
    return ""
  }
  raw = substr(s, start, i - start)
  if (raw ~ /^0[0-9]/) {
    sub(/^0+/, "", raw)
    if (raw == "") {
      raw = "0"
    }
  }
  return raw
}

function skip_word() {
  while (substr(s, i, 1) ~ /[a-z]/) {
    i++
  }
}

function parse_any(path,    c, num, child) {
  skip()
  c = substr(s, i, 1)
  if (c == "{") {
    parse_obj(path)
    return
  }
  if (c == "[") {
    parse_array()
    return
  }
  if (c == "\"") {
    parse_str()
    return
  }
  if (c == "-") {
    i++
    parse_num()
    return
  }
  if (c ~ /[0-9]/) {
    num = parse_num()
    if (num != "" && path != "") {
      VAL[path] = num
    }
    return
  }
  if (c ~ /[a-z]/) {
    skip_word()
  }
}

function parse_obj(path,    c, key, child) {
  i++
  while (1) {
    skip()
    c = substr(s, i, 1)
    if (c == "}") {
      i++
      return
    }
    if (c != "\"") {
      return
    }
    key = ""
    i++
    while (i <= length(s)) {
      c = substr(s, i, 1)
      if (c == "\"") {
        i++
        break
      }
      if (c == "\\") {
        i += 2
        continue
      }
      key = key c
      i++
    }
    skip()
    if (substr(s, i, 1) != ":") {
      return
    }
    i++
    if (path == "") {
      child = key
    } else {
      child = path "." key
    }
    parse_any(child)
    skip()
    c = substr(s, i, 1)
    if (c == ",") {
      i++
      continue
    }
    if (c == "}") {
      i++
      return
    }
    return
  }
}

function parse_array(    c) {
  i++
  while (1) {
    skip()
    c = substr(s, i, 1)
    if (c == "]") {
      i++
      return
    }
    parse_any("")
    skip()
    c = substr(s, i, 1)
    if (c == ",") {
      i++
      continue
    }
    if (c == "]") {
      i++
      return
    }
    return
  }
}

BEGIN {
  if (mode == "argv") {
    emit_argv()
    exit
  }
}

{
  line = $0
  sub(/\r$/, "", line)
  sub(/^[[:space:]]+/, "", line)
  sub(/[[:space:]]+$/, "", line)
  if (line ~ /^\{/ && line ~ /\}$/) {
    last = line
  }
}

END {
  if (mode != "usage" || last == "") {
    exit
  }
  s = last
  i = 1
  parse_any("")
  iv = VAL[inpath]
  ov = VAL[outpath]
  if (iv == "" || ov == "" || iv !~ /^[0-9]+$/ || ov !~ /^[0-9]+$/) {
    exit
  }
  printf "input=%s,output=%s", iv, ov
}
