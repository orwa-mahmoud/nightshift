# Reads one item's block and prints the order reminder for its start: the first line that says the
# item comes after other items ("after item 3", "after items 4 to 7", "after items 4, 5 and 6"),
# quoted, and which of those items are still open. -v open lists the numbers of the open items,
# space-separated. Prints nothing for an item with no such line.

function words(list, n,    i, out) {
  out = list[1]
  for (i = 2; i <= n; i++) out = out (i == n ? " and " : ", ") list[i]
  return out
}

!found {
  low = tolower($0)
  if (match(low, /after items? [0-9]+(( to | and |, )[0-9]+)*/)) {
    phrase = substr(low, RSTART, RLENGTH)
    quote = $0
    sub(/^[ \t]*(- )?/, "", quote)
    sub(/[ \t]+$/, "", quote)
    found = 1
  }
}

END {
  if (!found) exit
  n = split(phrase, w, /[ ,]+/)
  k = 0
  range = 0
  prev = ""
  for (i = 1; i <= n; i++) {
    if (w[i] ~ /^[0-9]+$/) {
      if (range && prev != "") {
        for (x = prev + 1; x <= w[i] + 0; x++) nums[++k] = x
        range = 0
      } else nums[++k] = w[i] + 0
      prev = w[i] + 0
    } else if (w[i] == "to") range = 1
  }
  m = split(open, o, " ")
  for (i = 1; i <= m; i++) isopen[o[i] + 0] = 1
  c = 0
  for (i = 1; i <= k; i++) if (nums[i] in isopen) still[++c] = nums[i]
  if (length(quote) > 200) quote = substr(quote, 1, 197) "..."
  if (c == 0) state = (k == 1 ? "it is ticked" : "all of them are ticked")
  else if (c == 1) state = "item " still[1] " is still open"
  else state = "items " words(still, c) " are still open"
  printf "order: this item says \"%s\" — %s.", quote, state
}
