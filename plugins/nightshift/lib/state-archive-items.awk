    function carries(line, want) { return want != "" && line ~ ("<!--[[:space:]]*id:[[:space:]]*" want "[[:space:]]*-->") }
    BEGIN { head = (mode == "closed" || mode == "open" || mode == "rest" || mode == "without"); got = 0 }
    { line = $0; sub(/\r$/, "", line) }
    !items { if (head) print; if (line ~ /^## Items[[:space:]]*$/) items = 1; next }
    done { if (head) print; next }
    line ~ /^## / { if (head) { printf "%s", blanks; print } blanks = ""; done = 1; next }
    line == "" { blanks = blanks $0 "\n"; next }
    line ~ /^- \[[ xX-]\]/ {
      if (mode == "open") take = (line ~ /^- \[ \]/)
      else if (mode == "rest") take = (line ~ /^- \[[xX]\]/ || line ~ /^- \[-]/)
      else if (mode == "one") { take = (!got && carries(line, id)); if (take) got = 1 }
      else if (mode == "without") take = !carries(line, id)
      else take = (line ~ /^- \[[xX]\]/)
      if (take) { if (head) printf "%s", blanks; print }
      blanks = ""
      next
    }
    line ~ /^[[:space:]]/ { if (take) { printf "%s", blanks; print } blanks = ""; next }
    { take = 0; if (head) { printf "%s", blanks; print } blanks = "" }
    END { if (head) printf "%s", blanks }
