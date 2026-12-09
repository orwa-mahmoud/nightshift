# Draws receipts/timeline.svg from one line per session, fields separated by the unit separator:
# label, start, end, working seconds, role (owner or other), ended, host, input, cache write,
# cache read, output. Prints the SVG, a unit separator, then the summary: how long the items took
# against one after another, and, when more than one ran at once, the most that did. Prints nothing
# when no session has a span.
#
# One row per item. Each session is a piece in its model's colour, from model-colours.tsv (-v colours).
# Pieces that follow each other share a line and run on to the next start; pieces that overlap take
# the next line. A coordinator tick recorded after a helper worked the item is not a piece, but its
# time and tokens count toward its model's legend total.
# Positions are integer hundredths of a pixel. The shift's span fills a plot 600 pixels wide, and
# the axis steps so its labels stay at least 60 pixels apart. -v tzoff is the local offset in
# seconds. The shift name and date come from the environment (NS_TL_SHIFT, NS_TL_DATE).

function dur(s) {
  if (s < 60) return s "s"
  if (s < 3600) return int(s / 60) "m " (s % 60) "s"
  return int(s / 3600) "h " int((s % 3600) / 60) "m"
}

function legtime(s,    h, m) {
  h = int(s / 3600)
  m = int((s % 3600) / 60)
  return sprintf("%dh %02dm", h, m)
}

function px(h,    n, f) {
  if (h < 0) h = 0
  n = int(h / 100)
  f = h % 100
  return sprintf("%d.%02d", n, f)
}

# chars <text> — how many characters it has. Run under LC_ALL=C, where length counts bytes, so a
# UTF-8 continuation byte is not counted.
function chars(s,    t) {
  t = s
  gsub(/[\200-\277]/, "", t)
  return length(t)
}

function xml(s) {
  gsub(/&/, "\\&amp;", s)
  gsub(/</, "\\&lt;", s)
  gsub(/>/, "\\&gt;", s)
  gsub(/"/, "\\&quot;", s)
  return s
}

function pretty(m,    n, p, i, out) {
  if (m !~ /^claude-/) return m
  sub(/^claude-/, "", m)
  sub(/-[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]$/, "", m)
  n = split(m, p, "-")
  out = toupper(substr(p[1], 1, 1)) substr(p[1], 2)
  if (n > 1) {
    out = out " " p[2]
    for (i = 3; i <= n; i++) out = out "." p[i]
  }
  return out
}

function model_name(host, helper,    n, i, parts, hm, h, m) {
  if (host == "") return ""
  n = split(host, parts, "+")
  for (i = 1; i <= n; i++) {
    split(parts[i], hm, "/")
    h = hm[1]
    m = hm[2]
    if (h == "-" || h == "unknown") h = ""
    if (m != "" && m != "-" && m != "unknown") return pretty(m)
  }
  split(parts[1], hm, "/")
  h = hm[1]
  if (h == "-" || h == "unknown" || !helper) return ""
  return h
}

function load_colours(    line, n, a) {
  if (colours_loaded) return
  colours_loaded = 1
  ncol = 0
  fallback = "#6B7280"
  while ((getline line < colours) > 0) {
    sub(/\r$/, "", line)
    if (line == "" || line ~ /^#/) continue
    n = split(line, a, "\t")
    if (n < 2 || a[1] == "") continue
    if (a[1] == "default") { fallback = a[2]; continue }
    ncol++
    ckey[ncol] = tolower(a[1])
    cval[ncol] = a[2]
  }
  close(colours)
}

function colour_of(name,    low, i, bestl) {
  load_colours()
  low = tolower(name)
  bestc = fallback
  bestl = 0
  for (i = 1; i <= ncol; i++) {
    if (index(low, ckey[i]) && length(ckey[i]) > bestl) {
      bestc = cval[i]
      bestl = length(ckey[i])
    }
  }
  return bestc
}

function scale(n,    unit, suffix, i, tenths) {
  if (n < 1000) return sprintf("%d", n + 0)
  split("1000 1000000 1000000000", unit, " ")
  split("k M B", suffix, " ")
  i = 1
  while (i < 3 && n >= unit[i + 1]) i++
  tenths = int((n * 10 + unit[i] / 2) / unit[i])
  if (tenths >= 10000 && i < 3) {
    i++
    tenths = int((n * 10 + unit[i] / 2) / unit[i])
  }
  return sprintf("%d.%d%s", int(tenths / 10), tenths % 10, suffix[i])
}

function hhmm(epoch,    local, sod, hh, mm) {
  local = epoch + tzoff
  sod = local % 86400
  if (sod < 0) sod += 86400
  hh = int(sod / 3600)
  mm = int((sod % 3600) / 60)
  return sprintf("%02d:%02d", hh, mm)
}

# xat <epoch> — where a moment sits on the plot.
function xat(t) { return plot_left + int((t - tmin) * plot_w / span) }

function step_of(span,    i, n, steps) {
  n = split("60 300 600 900 1800 3600 7200 10800 21600 43200 86400", steps, " ")
  for (i = 1; i <= n; i++) if (span <= steps[i] * 10) return steps[i] + 0
  return steps[n] + 0
}

function token_sum(a, b, c,    s, any) {
  s = 0
  any = 0
  if (a ~ /^[0-9]+$/) { s += a; any = 1 }
  if (b ~ /^[0-9]+$/) { s += b; any = 1 }
  if (c ~ /^[0-9]+$/) { s += c; any = 1 }
  tok_any = any
  return s
}

BEGIN { FS = "\037" }

{
  sub(/\r$/, "")
  if ($2 !~ /^[0-9]+$/ || $3 !~ /^[0-9]+$/) next
  n++
  lab[n] = $1
  ss[n] = $2 + 0
  se[n] = $3 + 0
  sw[n] = ($4 ~ /^[0-9]+$/) ? $4 + 0 : 0
  srole[n] = $5
  sended[n] = $6
  shost[n] = $7
  sin_[n] = $8
  scw[n] = $9
  scr[n] = $10
  sout[n] = $11
  if ($5 == "other") has_other[$1] = 1
}

END {
  if (n == 0) exit
  env_n = 0
  draw_n = 0
  for (i = 1; i <= n; i++) {
    if (!(lab[i] in item_ord)) {
      env_n++
      item_ord[lab[i]] = env_n
      env_label[env_n] = lab[i]
      env_s[env_n] = ss[i]
      env_e[env_n] = se[i]
      item_count[env_n] = 0
    } else {
      ix = item_ord[lab[i]]
      if (ss[i] < env_s[ix]) env_s[ix] = ss[i]
      if (se[i] > env_e[ix]) env_e[ix] = se[i]
    }
    # A coordinator's closing tick on an item a helper worked is not drawn. Every session counts
    # toward its model's legend total, and the legend lists a model that has a bar or a closing tick
    # that recorded tokens.
    book = has_other[lab[i]] && srole[i] == "owner" && sended[i] == "ticked"
    sname[i] = model_name(shost[i], srole[i] == "other")
    if (sname[i] == "") sname[i] = "unknown"
    tin = token_sum(sin_[i], scw[i], scr[i])
    sin_ok[i] = tok_any
    stin[i] = tin
    sout_ok[i] = (sout[i] ~ /^[0-9]+$/)
    stout[i] = sout_ok[i] ? sout[i] + 0 : 0
    name = sname[i]
    if (!book || stin[i] + stout[i] > 0) listed[name] = 1
    if (!(name in seen_model)) {
      seen_model[name] = 1
      acount++
      aname[acount] = name
      mwork[name] = 0
      mtin[name] = 0
      mtout[name] = 0
      min_ok[name] = 0
      mout_ok[name] = 0
    }
    mwork[name] += sw[i]
    if (sin_ok[i]) { mtin[name] += stin[i]; min_ok[name] = 1 }
    if (sout_ok[i]) { mtout[name] += stout[i]; mout_ok[name] = 1 }
    if (book) continue
    draw_n++
    draw[draw_n] = i
    ix = item_ord[lab[i]]
    item_count[ix]++
    item_at[ix, item_count[ix]] = i
    sd[i] = (se[i] <= ss[i]) ? ss[i] + 60 : se[i]
  }
  for (i = 1; i <= acount; i++) if (aname[i] in listed) { mcount++; mname[mcount] = aname[i] }

  for (i = 1; i <= env_n; i++) if (env_e[i] <= env_s[i]) env_e[i] = env_s[i] + 60
  for (i = 1; i <= env_n; i++) { order[i] = i; total += env_e[i] - env_s[i] }
  for (i = 2; i <= env_n; i++) {
    v = order[i]
    for (j = i - 1; j >= 1 && env_s[order[j]] > env_s[v]; j--) order[j + 1] = order[j]
    order[j + 1] = v
  }
  cs = env_s[order[1]]
  ce = env_e[order[1]]
  took = 0
  for (i = 2; i <= env_n; i++) {
    v = order[i]
    if (env_s[v] <= ce) { if (env_e[v] > ce) ce = env_e[v] }
    else { took += ce - cs; cs = env_s[v]; ce = env_e[v] }
  }
  took += ce - cs
  peak = 1
  for (i = 1; i <= env_n; i++) {
    c = 0
    for (j = 1; j <= env_n; j++) if (env_s[j] <= env_s[i] && env_e[j] > env_s[i]) c++
    if (c > peak) peak = c
  }

  if (draw_n == 0) {
    printf "\034\n"
    printf "Took %s. One after another it would have taken %s.", dur(took), dur(total)
    if (peak > 1) printf " At most %d at once.", peak
    printf "\n"
    print "In includes cached context re-read on every turn."
    exit
  }

  # Longest token total first, then the name, so the legend is the same on every runtime.
  for (i = 1; i <= mcount; i++) mord[i] = i
  for (i = 2; i <= mcount; i++) {
    v = mord[i]
    j = i - 1
    while (j >= 1 && model_after(mord[j], v)) {
      mord[j + 1] = mord[j]
      j--
    }
    mord[j + 1] = v
  }

  tmin = ""
  tmax = ""
  for (d = 1; d <= draw_n; d++) {
    i = draw[d]
    if (tmin == "" || ss[i] < tmin) tmin = ss[i]
    if (tmax == "" || sd[i] > tmax) tmax = sd[i]
  }

  # Lane: the first line whose previous piece has already ended. Then close each gap.
  for (ix = 1; ix <= env_n; ix++) {
    cnt = item_count[ix]
    for (a = 1; a <= cnt; a++) sord[a] = item_at[ix, a]
    for (a = 2; a <= cnt; a++) {
      v = sord[a]
      b = a - 1
      while (b >= 1 && session_after(sord[b], v)) {
        sord[b + 1] = sord[b]
        b--
      }
      sord[b + 1] = v
    }
    nl = 0
    for (a = 1; a <= cnt; a++) {
      i = sord[a]
      placed = 0
      for (L = 1; L <= nl; L++) {
        if (ss[i] >= lane_end[ix, L]) {
          lane_n[ix, L]++
          lane_at[ix, L, lane_n[ix, L]] = i
          lane_end[ix, L] = sd[i]
          placed = 1
          break
        }
      }
      if (!placed) {
        nl++
        lane_n[ix, nl] = 1
        lane_at[ix, nl, 1] = i
        lane_end[ix, nl] = sd[i]
      }
    }
    item_lanes[ix] = nl
    for (L = 1; L <= nl; L++) {
      for (a = 1; a < lane_n[ix, L]; a++) {
        i = lane_at[ix, L, a]
        nxt = lane_at[ix, L, a + 1]
        if (sd[i] < ss[nxt]) sd[i] = ss[nxt]
      }
    }
  }

  # The name column is as wide as the longest item name, at 7px a character, so no name is cut.
  label_w = 29800
  for (ix = 1; ix <= env_n; ix++) {
    if (item_lanes[ix] < 1) continue
    if (chars(env_label[ix]) * 700 > label_w) label_w = chars(env_label[ix]) * 700
  }
  label_right = 2000 + label_w
  plot_left = label_right + 3200
  plot_w = 60000
  span = tmax - tmin
  if (span < 1) span = 1
  lane_h = 1200
  item_gap = 1200
  legend_w = 35000
  legend_y = 1400
  legend_h = 1600 + mcount * 2200
  legend_bottom = legend_y + legend_h
  first_bar = legend_bottom
  if (first_bar < 9600) first_bar = 9600
  y = first_bar
  for (ix = 1; ix <= env_n; ix++) {
    if (item_lanes[ix] < 1) continue
    item_y[ix] = y
    y += item_lanes[ix] * lane_h + item_gap
  }
  grid_top = first_bar - 800
  grid_bottom = y
  axis_y = grid_bottom + 1800
  svg_h = axis_y + 3200
  content_right = plot_left + plot_w
  svg_w = content_right + 5200
  if (svg_w < 102000) svg_w = 102000
  legend_x = svg_w - 2000 - legend_w

  shift = ENVIRON["NS_TL_SHIFT"]
  date = ENVIRON["NS_TL_DATE"]
  if (shift != "" && date != "") title = shift " · " date
  else if (shift != "") title = shift
  else title = date

  print "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"" px(svg_w) "\" height=\"" px(svg_h) "\" font-family=\"-apple-system,Segoe UI,Helvetica,Arial,sans-serif\" font-size=\"12\">"
  print "<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>"
  print "<text x=\"20.00\" y=\"30.00\" font-size=\"16\" font-weight=\"600\">" xml(title) "</text>"
  print "<text x=\"20.00\" y=\"52.00\" fill=\"#666\">Work done one after another sits on one line; work done at the same time stacks.</text>"

  step = step_of(span)
  local_min = tmin + tzoff
  local_max = tmax + tzoff
  first = int((local_min + step - 1) / step) * step
  last = int(local_max / step) * step
  for (tick = first; tick <= last; tick += step) {
    epoch = tick - tzoff
    if (epoch < tmin || epoch > tmax) continue
    gx = xat(epoch)
    print "<line x1=\"" px(gx) "\" y1=\"" px(grid_top) "\" x2=\"" px(gx) "\" y2=\"" px(grid_bottom) "\" stroke=\"#e5e5e5\"/><text x=\"" px(gx) "\" y=\"" px(axis_y) "\" text-anchor=\"middle\" fill=\"#777\">" hhmm(epoch) "</text>"
  }

  for (ix = 1; ix <= env_n; ix++) {
    nl = item_lanes[ix]
    if (nl < 1) continue
    row = item_y[ix]
    label_y = row + nl * 600 + 400
    print "<text x=\"" px(label_right) "\" y=\"" px(label_y) "\" text-anchor=\"end\" fill=\"#222\">" xml(env_label[ix]) "</text>"
    minx = ""
    maxx = ""
    for (L = 1; L <= nl; L++) {
      for (a = 1; a <= lane_n[ix, L]; a++) {
        i = lane_at[ix, L, a]
        x = xat(ss[i])
        w = xat(sd[i]) - x
        if (w < 0) w = 0
        py = row + (L - 1) * lane_h
        if (minx == "" || x < minx) minx = x
        if (maxx == "" || x + w > maxx) maxx = x + w
        # The tooltip shows the session's own clock, not a gap closed up to the next piece.
        tip = env_label[ix] " · " sname[i] " · " hhmm(ss[i]) "–" hhmm(se[i] > ss[i] ? se[i] : ss[i])
        if (sin_ok[i]) tip = tip " · " scale(stin[i]) " in"
        if (sout_ok[i]) tip = tip " · " scale(stout[i]) " out"
        print "<rect x=\"" px(x) "\" y=\"" px(py) "\" width=\"" px(w) "\" height=\"" px(lane_h) "\" fill=\"" colour_of(sname[i]) "\"><title>" xml(tip) "</title></rect>"
      }
    }
    if (minx == "") continue
    print "<rect x=\"" px(minx) "\" y=\"" px(row) "\" width=\"" px(maxx - minx) "\" height=\"" px(nl * lane_h) "\" rx=\"1\" fill=\"none\" stroke=\"#9ca3af\" stroke-width=\"0.6\"/>"
  }

  print "<rect x=\"" px(legend_x) "\" y=\"" px(legend_y) "\" width=\"" px(legend_w) "\" height=\"" px(legend_h) "\" rx=\"6\" fill=\"#fafafa\" stroke=\"#ddd\"/>"
  for (i = 1; i <= mcount; i++) {
    name = mname[mord[i]]
    sy = legend_y + 1000 + (i - 1) * 2200
    totals = legtime(mwork[name])
    if (min_ok[name]) totals = totals " · " scale(mtin[name]) " in"
    if (mout_ok[name]) totals = totals " · " scale(mtout[name]) " out"
    print "<rect x=\"" px(legend_x + 1200) "\" y=\"" px(sy) "\" width=\"12.00\" height=\"12.00\" rx=\"2\" fill=\"" colour_of(name) "\"/><text x=\"" px(legend_x + 3000) "\" y=\"" px(sy + 1000) "\" font-weight=\"600\">" xml(name) "</text><text x=\"" px(legend_x + legend_w - 1000) "\" y=\"" px(sy + 1000) "\" text-anchor=\"end\" fill=\"#444\">" xml(totals) "</text>"
  }
  print "</svg>"

  printf "\034\n"
  printf "Took %s. One after another it would have taken %s.", dur(took), dur(total)
  if (peak > 1) printf " At most %d at once.", peak
  printf "\n"
  print "In includes cached context re-read on every turn."
}

# a should be ordered after b when its token total is smaller, or the name is later.
function model_after(a, b,    na, nb) {
  na = mname[a]
  nb = mname[b]
  if (mtin[na] != mtin[nb]) return mtin[na] < mtin[nb]
  return na > nb
}

# Session a is drawn after b when it starts later, then ends later, then its model sorts later.
function session_after(a, b) {
  if (ss[a] != ss[b]) return ss[a] > ss[b]
  if (sd[a] != sd[b]) return sd[a] > sd[b]
  if (sname[a] != sname[b]) return sname[a] > sname[b]
  return a > b
}
