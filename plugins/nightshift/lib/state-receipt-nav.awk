# Put the navigation line under the first heading, between the nightshift:nav markers.
# NS_RECEIPT_NAV is that line. A receipt with no heading is printed unchanged.
BEGIN { nav = ENVIRON["NS_RECEIPT_NAV"] }
function blank(s) { return s ~ /^[[:space:]]*$/ }
function is_open(s) { return s == "<!-- nightshift:nav -->" }
function is_close(s) { return s == "<!-- /nightshift:nav -->" }
{
  raw[NR] = $0
  line = $0
  sub(/\r$/, "", line)
  text[NR] = line
}
END {
  n = NR
  h = 0
  for (i = 1; i <= n; i++) if (text[i] ~ /^# /) { h = i; break }
  if (h == 0) {
    for (i = 1; i <= n; i++) print raw[i]
    exit
  }
  start = 0
  for (i = h + 1; i <= n; i++) {
    if (blank(text[i])) continue
    if (is_open(text[i])) start = i
    break
  }
  end = 0
  if (start) for (i = start + 1; i <= n; i++) if (is_close(text[i])) { end = i; break }
  if (start && end && end == start + 2 && text[start + 1] == nav) {
    for (i = 1; i <= n; i++) print raw[i]
    exit
  }
  if (start && end) {
    for (i = 1; i <= start; i++) print raw[i]
    print nav
    for (i = end; i <= n; i++) print raw[i]
    exit
  }
  for (i = 1; i <= h; i++) print raw[i]
  print ""
  print "<!-- nightshift:nav -->"
  print nav
  print "<!-- /nightshift:nav -->"
  print ""
  skipped = 0
  for (i = h + 1; i <= n; i++) {
    if (is_open(text[i])) {
      closeat = 0
      for (j = i + 1; j <= n; j++) if (is_close(text[j])) { closeat = j; break }
      if (closeat) { i = closeat; continue }
    }
    if (!skipped && blank(text[i])) { skipped = 1; continue }
    skipped = 1
    print raw[i]
  }
}
