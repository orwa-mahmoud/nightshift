# Time the coordinator spent on an item while a helper or reviewer was working a different item.
# One line per session, fields separated by the unit separator: label, start, end, working seconds,
# and role (`owner` or `other`). Prints one line per label that has such time, label and seconds.
# A helper working the same item is that item's work, not coordination. Overlapping helpers count
# once. The seconds never exceed the session's own working time.

function cover(i,    j, m, t, a, b, k, cs, ce, overlap) {
  m = 0
  for (j = 1; j <= n; j++) {
    if (role[j] != "other" || label[j] == label[i]) continue
    a = s[j]
    b = e[j]
    if (a < s[i]) a = s[i]
    if (b > e[i]) b = e[i]
    if (b <= a) continue
    m++
    as[m] = a
    ae[m] = b
  }
  if (m == 0) return 0
  for (t = 2; t <= m; t++) {
    a = as[t]
    b = ae[t]
    k = t - 1
    while (k >= 1 && as[k] > a) {
      as[k + 1] = as[k]
      ae[k + 1] = ae[k]
      k--
    }
    as[k + 1] = a
    ae[k + 1] = b
  }
  cs = as[1]
  ce = ae[1]
  overlap = 0
  for (t = 2; t <= m; t++) {
    if (as[t] <= ce) { if (ae[t] > ce) ce = ae[t] }
    else { overlap += ce - cs; cs = as[t]; ce = ae[t] }
  }
  overlap += ce - cs
  if (overlap > w[i]) overlap = w[i]
  return overlap
}

BEGIN { FS = "\037" }

NF >= 5 && $2 ~ /^[0-9]+$/ && $3 ~ /^[0-9]+$/ && $4 ~ /^[0-9]+$/ {
  n++
  label[n] = $1
  s[n] = $2 + 0
  e[n] = $3 + 0
  w[n] = $4 + 0
  role[n] = $5
}

END {
  for (i = 1; i <= n; i++) {
    if (role[i] != "owner" || w[i] <= 0 || e[i] <= s[i]) continue
    got = cover(i)
    if (got <= 0) continue
    coord[label[i]] += got
  }
  for (name in coord) if (coord[name] > 0) printf "%s\037%d\n", name, coord[name]
}
