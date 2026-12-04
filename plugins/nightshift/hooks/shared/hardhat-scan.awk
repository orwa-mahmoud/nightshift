# One linear scan of a shell command. The caller appends a marker and sets RS to it, so the
# command is one record, newlines included. NR other than 1 means the marker occurred in the
# command: print ERR and exit 2, and the caller uses its other scan.
#
# mode=writes  — events for the write-target scan. OK, then W/R/S/B <len> and the bytes, and X.
# mode=split   — tokens. OK, then <len> and the bytes. ERR when a quote is left open.
# mode=scrub   — the command with a literal -m/--message value replaced by MSG.
# mode=append  — the one literal >> target, or ERR when this is not that command.

function put(tag, s) {
  printf "%s%c%s%c", tag, 0, s, 0
}

function tok_clear() { tok = "" }

function commit_word() {
  if (tok == "") return
  if (redir == 1) put("R", tok)
  else if (redir != 2) put("W", tok)
  tok = ""
  redir = 0
}

function flush_command() {
  commit_word()
  printf "X%c", 0
}

function is_fd(s) {
  return s != "" && s !~ /[^0-9]/
}

function take_sub(s, i,    n, nest, inner, c, q) {
  n = length(s)
  nest = 1
  inner = ""
  q = ""
  while (i <= n && nest > 0) {
    c = substr(s, i, 1)
    if (q != "") {
      inner = inner c
      if (c == "\\" && q == "\"") {
        i++
        if (i > n) break
        inner = inner substr(s, i, 1)
      } else if (c == q) {
        q = ""
      }
      i++
      continue
    }
    if (c == "'" || c == "\"") {
      q = c
      inner = inner c
    } else if (c == "(") {
      nest++
      inner = inner c
    } else if (c == ")") {
      nest--
      if (nest > 0) inner = inner c
    } else inner = inner c
    i++
  }
  if (inner != "") put("S", inner)
  return i
}

function take_bt(s, i,    n, inner, c) {
  n = length(s)
  inner = ""
  while (i <= n) {
    c = substr(s, i, 1)
    i++
    if (c == "`") break
    inner = inner c
  }
  if (inner != "") put("B", inner)
  return i
}

function scan_writes(s,    i, n, c, nxt) {
  n = length(s)
  i = 1
  tok = ""
  quote = ""
  redir = 0
  while (i <= n) {
    c = substr(s, i, 1)
    if (quote != "") {
      if (c == quote) { quote = ""; i++; continue }
      if (quote == "\"" && c == "\\") {
        i++
        if (i > n) break
        tok = tok substr(s, i, 1)
        i++
        continue
      }
      if (quote == "\"" && c == "$" && substr(s, i + 1, 1) == "(") {
        i += 2
        i = take_sub(s, i)
        continue
      }
      if (quote == "\"" && c == "`") {
        i++
        i = take_bt(s, i)
        continue
      }
      tok = tok c
      i++
      continue
    }
    if (c == "'") { quote = "'"; i++; continue }
    if (c == "\"") { quote = "\""; i++; continue }
    if (c == "\\" && substr(s, i + 1, 1) == "\n") { i += 2; continue }
    if (c == "\n" || c == "\r") {
      commit_word()
      flush_command()
      i++
      if (c == "\r" && substr(s, i, 1) == "\n") i++
      continue
    }
    if (c == " " || c == "\t") { commit_word(); i++; continue }
    if (c == "#" && tok == "") {
      while (i <= n && substr(s, i, 1) != "\n") i++
      continue
    }
    if (c == "$" && substr(s, i + 1, 1) == "(") {
      commit_word()
      i += 2
      i = take_sub(s, i)
      continue
    }
    if (c == "`") {
      commit_word()
      i++
      i = take_bt(s, i)
      continue
    }
    if (c == ">") {
      if (is_fd(tok)) tok = ""
      else commit_word()
      i++
      if (i <= n && substr(s, i, 1) == ">") i++
      if (i <= n && substr(s, i, 1) == "|") i++
      redir = 1
      continue
    }
    if (c == "<") {
      if (is_fd(tok)) tok = ""
      else commit_word()
      i++
      if (i <= n && substr(s, i, 1) == "<") {
        i++
        if (i <= n && substr(s, i, 1) == "-") i++
      }
      redir = 2
      continue
    }
    if (c == "&") {
      nxt = substr(s, i + 1, 1)
      if (nxt == ">") {
        commit_word()
        i += 2
        if (i <= n && substr(s, i, 1) == ">") i++
        redir = 1
        continue
      }
      flush_command()
      if (nxt == "&") i += 2
      else i++
      continue
    }
    if (c == "|" || c == ";" || c == "(" || c == ")") {
      flush_command()
      if (c == "|" && (substr(s, i + 1, 1) == "|" || substr(s, i + 1, 1) == "&")) i += 2
      else i++
      continue
    }
    if (c == "{" || c == "}") { commit_word(); i++; continue }
    tok = tok c
    i++
  }
  flush_command()
}

function emit_split() {
  if (tok == "") return
  printf "%s%c", tok, 0
  tok = ""
}

function scan_split(s,    i, n, c) {
  n = length(s)
  i = 1
  tok = ""
  quote = ""
  while (i <= n) {
    c = substr(s, i, 1)
    if (quote != "") {
      if (c == quote) quote = ""
      else tok = tok c
      i++
      continue
    }
    if (c == "'" || c == "\"") { quote = c; i++; continue }
    if (c ~ /[[:space:]]/) { emit_split(); i++; continue }
    tok = tok c
    i++
  }
  if (quote != "") exit 2
  emit_split()
}

function scan_scrub(s,    n, i, start, option_length, previous, nextc, j, k, quote, ch, dynamic, closed) {
  n = length(s)
  i = 1
  while (i <= n) {
    start = i
    option_length = 0
    while (i <= n) {
      previous = (i == 1 ? "" : substr(s, i - 1, 1))
      option_length = 0
      if (previous == "" || previous == " " || previous == "\t" || previous == "\n") {
        if (substr(s, i, 9) == "--message") {
          nextc = substr(s, i + 9, 1)
          if (nextc == "" || nextc == "=" || nextc == " " || nextc == "\t" || nextc == "\n" || nextc == "'" || nextc == "\"")
            option_length = 9
        } else if (substr(s, i, 2) == "-m") {
          nextc = substr(s, i + 2, 1)
          if (nextc == "" || nextc == "=" || nextc == " " || nextc == "\t" || nextc == "\n" || nextc == "'" || nextc == "\"")
            option_length = 2
        }
      }
      if (option_length > 0) break
      i++
    }
    if (i > start) printf "%s", substr(s, start, i - start)
    if (i > n) break
    j = i + option_length
    if (substr(s, j, 1) == "=") j++
    while (j <= n && (substr(s, j, 1) == " " || substr(s, j, 1) == "\t" || substr(s, j, 1) == "\n")) j++
    quote = substr(s, j, 1)
    if (quote == "'") {
      k = j + 1
      while (k <= n && substr(s, k, 1) != "'") k++
      if (k <= n) {
        printf "%sMSG", substr(s, i, j - i)
        i = k + 1
        continue
      }
    } else if (quote == "\"") {
      k = j + 1
      dynamic = 0
      closed = 0
      while (k <= n) {
        ch = substr(s, k, 1)
        if (ch == "\\") { k += 2; continue }
        if (ch == "\"") { closed = 1; break }
        if (ch == "`" || (ch == "$" && substr(s, k + 1, 1) == "(")) dynamic = 1
        k++
      }
      if (closed) {
        if (dynamic) printf "%s", substr(s, i, k - i + 1)
        else printf "%sMSG", substr(s, i, j - i)
        i = k + 1
        continue
      }
    }
    printf "%s", substr(s, i, 1)
    i++
  }
}

function scan_append(s,    i, n, c, nxt, q, appends, extra, extras, target, collecting, word, first, k) {
  n = length(s)
  i = 1
  q = ""
  appends = 0
  extra = 0
  extras = 0
  target = ""
  collecting = 0
  word = ""
  while (i <= n) {
    c = substr(s, i, 1)
    nxt = substr(s, i + 1, 1)
    if (q != "") {
      if (c == "\\" && q == "\"") { i += 2; continue }
      if (c == q) { q = ""; i++; continue }
      if (q == "\"" && (c == "$" || c == "`")) { printf "ERR\n"; exit 2 }
      i++
      continue
    }
    if (c == "'" || c == "\"") {
      if (collecting) {
        q = c
        i++
        while (i <= n && substr(s, i, 1) != q) {
          if (q == "\"" && (substr(s, i, 1) == "$" || substr(s, i, 1) == "`")) { printf "ERR\n"; exit 2 }
          word = word substr(s, i, 1)
          i++
        }
        if (i > n) { printf "ERR\n"; exit 2 }
        target = word
        collecting = 0
        word = ""
        q = ""
        i++
        continue
      }
      q = c
      i++
      continue
    }
    if (c == "$" || c == "`" || c == "(") { printf "ERR\n"; exit 2 }
    if (c == ">" && nxt == ">") {
      appends++
      collecting = 1
      word = ""
      i += 2
      while (i <= n && (substr(s, i, 1) == " " || substr(s, i, 1) == "\t")) i++
      continue
    }
    if (c == ">") { extra++; i++; continue }
    if (c == "<" && nxt == "<") { collecting = 0; i += 2; continue }
    if (c == "<") { extra++; i++; continue }
    if (c == "|" || c == ";") { extras++; collecting = 0; i++; continue }
    if (c == "&") {
      extras++
      collecting = 0
      if (nxt == "&") i += 2
      else i++
      continue
    }
    if (collecting) {
      if (c == " " || c == "\t" || c == "\n") {
        if (word != "") { target = word; collecting = 0; word = "" }
        i++
        continue
      }
      word = word c
      i++
      continue
    }
    i++
  }
  if (q != "") { printf "ERR\n"; exit 2 }
  if (appends != 1 || extra != 0 || extras != 0) { printf "ERR\n"; exit 2 }
  if (target == "") target = word
  if (target == "") { printf "ERR\n"; exit 2 }
  if (index(target, "*") || index(target, "?") || index(target, "[")) { printf "ERR\n"; exit 2 }
  k = 1
  while (k <= n && substr(s, k, 1) ~ /[[:space:]]/) k++
  first = ""
  while (k <= n && substr(s, k, 1) !~ /[[:space:]]/) { first = first substr(s, k, 1); k++ }
  if (first != "echo" && first != "printf" && first != "cat" && substr(first, 1, 1) != "'" && substr(first, 1, 1) != "\"") {
    printf "ERR\n"
    exit 2
  }
  printf "OK\n%s", target
}

END {
  if (NR != 1) { printf "ERR\n"; exit 2 }
  if (mode == "writes") { printf "OK%c", 0; scan_writes($0); exit 0 }
  if (mode == "split") { scan_split($0); exit 0 }
  if (mode == "scrub") { printf "OK\n"; scan_scrub($0); exit 0 }
  if (mode == "append") { scan_append($0); exit 0 }
  printf "ERR\n"
  exit 2
}
