# One pass over a transcript. mode=cut needs bound; mode=last; mode=intervals needs kind.
# A timestamp is the line's last "timestamp":"YYYY-MM-DDTHH:MM:SS[.fraction]Z". The clock is UTC.
# An unusable stamp is no stamp, the same as a line the date command refuses.

function days_from_civil(y, m, d,    era, yoe, doy, doe) {
  y -= (m <= 2)
  era = int(y / 400)
  yoe = y - era * 400
  doy = int((153 * (m + (m > 2 ? -3 : 9)) + 2) / 5) + d - 1
  doe = yoe * 365 + int(yoe / 4) - int(yoe / 100) + doy
  return era * 146097 + doe - 719468
}

function month_days(y, m) {
  if (m == 2) {
    if ((y % 4 == 0 && y % 100 != 0) || y % 400 == 0) return 29
    return 28
  }
  if (m == 4 || m == 6 || m == 9 || m == 11) return 30
  if (m >= 1 && m <= 12) return 31
  return 0
}

function epoch_of(iso,    y, mo, d, h, mi, s) {
  epoch_bad = 1
  if (iso !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]$/) return 0
  y = substr(iso, 1, 4) + 0
  mo = substr(iso, 6, 2) + 0
  d = substr(iso, 9, 2) + 0
  h = substr(iso, 12, 2) + 0
  mi = substr(iso, 15, 2) + 0
  s = substr(iso, 18, 2) + 0
  if (mo < 1 || mo > 12 || d < 1 || d > month_days(y, mo)) return 0
  if (h > 23 || mi > 59 || s > 59) return 0
  epoch_bad = 0
  return days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s
}

function line_epoch(line,    rest, last, iso, e) {
  epoch_ok = 0
  rest = line
  last = ""
  while (match(rest, /"timestamp":"[0-9-]*T[0-9:]*[.0-9]*Z"/)) {
    last = substr(rest, RSTART, RLENGTH)
    rest = substr(rest, RSTART + 1)
  }
  if (last == "") return 0
  if (!match(last, /"timestamp":"[0-9-]*T[0-9:]*/)) return 0
  iso = substr(last, RSTART + 13, RLENGTH - 13)
  e = epoch_of(iso)
  if (epoch_bad) return 0
  epoch_ok = 1
  return e + 0
}

function completed_at(line,    n) {
  if (!match(line, /"completed_at":[0-9]+/)) return ""
  n = substr(line, RSTART + 15, RLENGTH - 15)
  if (n !~ /^[0-9]+$/) return ""
  return n
}

BEGIN { past = 0; last = 0; n = 0; best = 0; seen = 0; failed = "" }

mode == "cut" || mode == "last" || mode == "intervals" {
  n++
  e = line_epoch($0)
  ok = epoch_ok
  if (mode == "cut") {
    if (!ok) {
      if (!past) last = n
    } else if (e + 0 <= bound + 0) {
      last = n
    } else {
      past = 1
    }
    next
  }
  if (mode == "last") {
    if (ok && (seen == 0 || e + 0 > best + 0)) { best = e + 0; seen = 1 }
    next
  }
  at = (ok ? (e + 0) : "")
  if (kind == "rollout") {
    if (failed != "" && index($0, "\"type\":\"task_started\"")) {
      if (at != "") printf "%s\t%s\n", failed, at
      failed = ""
      next
    }
    if (index($0, "usage_limit_exceeded")) {
      if (at == "") at = completed_at($0)
      if (at == "") next
      if (failed != "") printf "%s\t\n", failed
      failed = at
    }
    next
  }
  if (failed != "" && index($0, "\"type\":\"user\"") && index($0, "\"isMeta\":true") == 0 && index($0, "\"tool_use_id\"") == 0 && index($0, "Usage limit reached") == 0) {
    if (at != "") printf "%s\t%s\n", failed, at
    failed = ""
  }
  if (index($0, "Usage limit reached") && index($0, "\"isMeta\":true") && at != "") {
    if (failed != "") printf "%s\t\n", failed
    failed = at
  }
}

END {
  if (mode == "cut") printf "%s", last + 0
  else if (mode == "last") {
    if (!seen) exit 1
    printf "%s", best + 0
  } else if (mode == "intervals" && failed != "") {
    printf "%s\t\n", failed
  }
}
