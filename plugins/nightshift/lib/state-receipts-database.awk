# state-receipts-database.awk — the database diagram, drawn from the rows the facts files hold.
#
# Input: the rows state-receipts-database-rows.awk prints, in item order: item, database, table,
# change, column, type, detail, references, separated by tabs. -v net=1 draws the shift's net
# change across every item and names the item that made each mark; without it the rows are one
# item's and carry no item names. Prints one SVG, or nothing when no table is left to draw.
#
# A row with no column is about the table: new, removed, changed, context, or "renamed from <old>".
# A row with a column is about that column: added, removed, changed, kept (shown for context), or
# "renamed from <old>"; a column row with no change is kept. A table added and removed within the
# rows is left out, and so is a column added and removed, or removed from a table that is new.
#
# Drawing: a box 320 wide, a 30-high header and a 22-high row per column; new tables green,
# removed red and dashed, changed amber, context grey and dashed with "… unchanged columns".
# Boxes stand in columns 400 apart, a table left of the tables that refer to it, stacked 20
# apart, 20 around the edge. A relationship is a curve from the referenced table to the referring
# column, a bar at the one end and a crow's foot at the many end, coloured by what changed.

BEGIN {
  FS = "\t"
  BOX = 320; HEAD = 30; ROW = 22; GAPX = 400; GAPY = 20; EDGE = 20; DBHEAD = 28
  ndb = 0
}

function esc(s) {
  gsub(/&/, "\\&amp;", s)
  gsub(/</, "\\&lt;", s)
  gsub(/>/, "\\&gt;", s)
  gsub(/"/, "\\&quot;", s)
  return s
}

# chars <text> — how many characters it has. Run under LC_ALL=C, where length counts bytes, so a
# UTF-8 continuation byte is not counted.
function chars(s,   t) {
  t = s
  gsub(/[\200-\277]/, "", t)
  return length(t)
}

# cut <text> <n> — the text, or its first n-1 characters and an ellipsis when it is longer than n.
function cut(s, n,   i, b, c, out) {
  if (chars(s) <= n) return s
  c = 0
  out = ""
  for (i = 1; i <= length(s); i++) {
    b = substr(s, i, 1)
    if (b !~ /[\200-\277]/) { c++; if (c > n - 1) break }
    out = out b
  }
  return out "…"
}

# room <n> — how many 11px characters fit on a row's right beside n 12px characters on its left: the
# box less 32 for padding and the gap, at 7.2 and 6.6 wide a character.
function room(n) {
  return int(((BOX - 32) * 10 - 72 * n) / 66)
}

function lowerword(s,   w) {
  w = tolower(s)
  sub(/^[ \t]+/, "", w)
  return w
}

function addnote(d, it) {
  if (!net || it == "") return d
  return (d == "") ? "item " it : d " · item " it
}

function table(db, t,   k) {
  if (!(db in dbseen)) { dbseen[db] = 1; dbname[++ndb] = db; ntab[db] = 0 }
  k = db SUBSEP t
  if (!(k in tseen)) { tseen[k] = 1; tname[db, ++ntab[db]] = t; tstate[k] = ""; ncol[k] = 0 }
  return k
}

function column(k, c,   ck) {
  ck = k SUBSEP c
  if (!(ck in cseen)) { cseen[ck] = 1; cname[k, ++ncol[k]] = c; cstate[ck] = "" }
  return ck
}

function drop_table(k) { tstate[k] = "gone" }

function table_row(db, t, ch,   k, w, old, ok) {
  k = table(db, t)
  w = lowerword(ch)
  if (w ~ /^renamed from /) {
    old = ch; sub(/^[ \t]*[Rr]enamed from[ \t]+/, "", old)
    ok = table(db, old)
    if (tstate[ok] == "new") drop_table(ok); else tstate[ok] = "removed"
    tstate[k] = "new"; tnote[k] = "renamed from " old; renamed[k] = ok
    return
  }
  if (w == "new") { tstate[k] = "new"; return }
  if (w == "removed") { if (tstate[k] == "new") drop_table(k); else tstate[k] = "removed"; return }
  if (w == "changed") { if (tstate[k] != "new") tstate[k] = "changed"; return }
  if (tstate[k] == "") tstate[k] = "context"
}

function column_row(db, t, c, ch, ty, de, rf, it,   k, ck, w, old, ock) {
  k = table(db, t)
  w = lowerword(ch)
  if (tstate[k] == "" || tstate[k] == "gone") tstate[k] = (w == "" || w == "kept") ? "context" : "changed"
  if (tstate[k] == "context" && w != "" && w != "kept") tstate[k] = "changed"
  if (w ~ /^renamed from /) {
    old = ch; sub(/^[ \t]*[Rr]enamed from[ \t]+/, "", old)
    ock = column(k, old)
    if (cstate[ock] == "added" || tstate[k] == "new") cstate[ock] = "gone"; else { cstate[ock] = "removed"; cdet[ock] = addnote("", it) }
    ck = column(k, c)
    cstate[ck] = "added"; ctype[ck] = ty; cdet[ck] = addnote("was " old, it); if (rf != "") cref[ck] = rf
    return
  }
  ck = column(k, c)
  if (ty != "") ctype[ck] = ty
  if (rf != "") cref[ck] = rf
  if (w == "added") { cstate[ck] = "added"; cdet[ck] = addnote(de, it); return }
  if (w == "removed") { if (cstate[ck] == "added" || tstate[k] == "new") cstate[ck] = "gone"; else { cstate[ck] = "removed"; cdet[ck] = addnote(de, it) }; return }
  if (w == "changed") { if (cstate[ck] != "added") { cstate[ck] = "changed"; cdet[ck] = addnote(de, it) } else cdet[ck] = addnote(de, it); return }
  if (cstate[ck] == "") { cstate[ck] = "kept"; if (de != "") cdet[ck] = de }
}

{
  sub(/\r$/, "")
  if ($3 == "") next
  db = ($2 == "") ? "database" : $2
  if ($5 == "") table_row(db, $3, $4)
  else column_row(db, $3, $5, $4, $6, $7, $8, $1)
}

function rows_of(k,   i, n) {
  n = 0
  for (i = 1; i <= ncol[k]; i++) if (cstate[k SUBSEP cname[k, i]] != "gone") n++
  if (tstate[k] == "context") n++
  return n
}

function style(s) {
  if (s == "new") { border = "#1a7f37"; fill = "#e6f4ea"; dash = ""; mark = "＋ " }
  else if (s == "removed") { border = "#cf222e"; fill = "#fde8e8"; dash = " stroke-dasharray=\"6 4\""; mark = "－ " }
  else if (s == "changed") { border = "#9a6700"; fill = "#fff8e1"; dash = ""; mark = "～ " }
  else { border = "#8c959f"; fill = "#f6f8fa"; dash = " stroke-dasharray=\"6 4\""; mark = "" }
}

function draw_box(k, x, y,   i, n, ck, s, ry, bg, left, right, strike, h, name) {
  style(tstate[k])
  n = rows_of(k)
  h = HEAD + ROW * n
  name = tname_of[k]
  printf "<rect x=\"%d\" y=\"%d\" width=\"%d\" height=\"%d\" rx=\"8\" fill=\"#ffffff\"/>\n", x, y, BOX, h
  printf "<path d=\"M%d %d a8 8 0 0 1 8 -8 h%d a8 8 0 0 1 8 8 v%d h-%d z\" fill=\"%s\"/>\n", x, y + 8, BOX - 16, HEAD - 8, BOX, fill
  printf "<rect x=\"%d\" y=\"%d\" width=\"%d\" height=\"%d\" rx=\"8\" fill=\"none\" stroke=\"%s\" stroke-width=\"1.5\"%s/>\n", x, y, BOX, h, border, dash
  printf "<line x1=\"%d\" y1=\"%d\" x2=\"%d\" y2=\"%d\" stroke=\"%s\"/>\n", x, y + HEAD, x + BOX, y + HEAD, border
  strike = (tstate[k] == "removed") ? " text-decoration=\"line-through\"" : ""
  printf "<text x=\"%d\" y=\"%d\" class=\"h\"%s>%s</text>\n", x + 10, y + 20, strike, esc(cut(mark name (tnote[k] != "" ? "  · " tnote[k] : ""), 38))
  ry = y + HEAD
  for (i = 1; i <= ncol[k]; i++) {
    ck = k SUBSEP cname[k, i]
    s = cstate[ck]
    if (s == "gone") continue
    rowy[ck] = ry + ROW / 2
    bg = ""; left = cname[k, i]; right = ctype[ck]; strike = ""
    if (tstate[k] == "changed" || tstate[k] == "context") {
      if (s == "added") { bg = "#dafbe1"; left = "＋ " left; if (cdet[ck] != "") right = cdet[ck] (ctype[ck] != "" ? "  " ctype[ck] : "") }
      else if (s == "removed") { bg = "#ffebe9"; left = "－ " left; strike = " text-decoration=\"line-through\""; if (cdet[ck] != "") right = cdet[ck] }
      else if (s == "changed") { bg = "#fff8c5"; left = "～ " left; if (cdet[ck] != "") right = cdet[ck] }
    } else if (tstate[k] == "removed") strike = " text-decoration=\"line-through\""
    if (bg != "") printf "<rect x=\"%d\" y=\"%d\" width=\"%d\" height=\"%d\" fill=\"%s\"/>\n", x + 1, ry, BOX - 2, ROW, bg
    left = cut(left, 19)
    printf "<text x=\"%d\" y=\"%d\" class=\"c\"%s>%s</text>\n", x + 10, ry + 15, strike, esc(left)
    printf "<text x=\"%d\" y=\"%d\" class=\"t\" text-anchor=\"end\"%s>%s</text>\n", x + BOX - 10, ry + 15, strike, esc(cut(right, room(chars(left))))
    ry += ROW
  }
  if (tstate[k] == "context") printf "<text x=\"%d\" y=\"%d\" class=\"t\">… unchanged columns</text>\n", x + 10, ry + 15
}

END {
  any = 0
  for (d = 1; d <= ndb; d++) {
    db = dbname[d]
    for (i = 1; i <= ntab[db]; i++) {
      k = db SUBSEP tname[db, i]
      tname_of[k] = tname[db, i]
      if (tstate[k] == "gone" || tstate[k] == "") continue
      any = 1
    }
  }
  if (!any) exit 0

  # Levels: a table stands one column right of every table it refers to.
  for (d = 1; d <= ndb; d++) {
    db = dbname[d]
    for (i = 1; i <= ntab[db]; i++) level[db SUBSEP tname[db, i]] = 0
    for (pass = 1; pass <= ntab[db]; pass++) {
      for (i = 1; i <= ntab[db]; i++) {
        k = db SUBSEP tname[db, i]
        if (tstate[k] == "gone" || tstate[k] == "") continue
        for (j = 1; j <= ncol[k]; j++) {
          ck = k SUBSEP cname[k, j]
          if (cstate[ck] == "gone" || !(ck in cref)) continue
          rt = cref[ck]; sub(/\..*$/, "", rt)
          rk = db SUBSEP rt
          if (rk == k || !(rk in tseen) || tstate[rk] == "gone" || tstate[rk] == "") continue
          if (level[k] < level[rk] + 1 && level[rk] + 1 < ntab[db]) level[k] = level[rk] + 1
        }
        if ((k in renamed) && tstate[renamed[k]] != "gone" && level[k] < level[renamed[k]] + 1 && level[renamed[k]] + 1 < ntab[db]) level[k] = level[renamed[k]] + 1
      }
    }
  }

  # Positions: stacked per level within each database, databases one below the other.
  top = EDGE
  maxlvl = 0
  for (d = 1; d <= ndb; d++) {
    db = dbname[d]
    shown = 0
    for (i = 1; i <= ntab[db]; i++) { k = db SUBSEP tname[db, i]; if (tstate[k] != "gone" && tstate[k] != "") shown++ }
    if (!shown) continue
    if (ndb > 1) { dbhead[d] = top; top += DBHEAD }
    for (l = 0; l <= ntab[db]; l++) stack[l] = top
    bottom = top
    for (i = 1; i <= ntab[db]; i++) {
      k = db SUBSEP tname[db, i]
      if (tstate[k] == "gone" || tstate[k] == "") continue
      l = level[k]
      if (l > maxlvl) maxlvl = l
      bx[k] = EDGE + l * GAPX
      by[k] = stack[l]
      stack[l] += HEAD + ROW * rows_of(k) + GAPY
      if (stack[l] > bottom) bottom = stack[l]
    }
    top = bottom
  }
  width = EDGE + maxlvl * GAPX + BOX + EDGE
  height = top - GAPY + EDGE

  printf "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 %d %d\" width=\"%d\" height=\"%d\" role=\"img\" aria-label=\"Database changes\">\n", width, height, width, height
  printf "<style>.h{font:600 13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#1f2328}.c{font:12px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#1f2328}.t{font:11px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;fill:#57606a}.d{font:600 13px system-ui,-apple-system,'Segoe UI',sans-serif;fill:#57606a}</style>\n"
  printf "<rect width=\"%d\" height=\"%d\" fill=\"#ffffff\"/>\n", width, height
  for (d = 1; d <= ndb; d++) if (d in dbhead) printf "<text x=\"%d\" y=\"%d\" class=\"d\">%s</text>\n", EDGE, dbhead[d] + 18, esc(dbname[d])

  for (d = 1; d <= ndb; d++) {
    db = dbname[d]
    for (i = 1; i <= ntab[db]; i++) {
      k = db SUBSEP tname[db, i]
      if (k in bx) draw_box(k, bx[k], by[k])
    }
  }

  # Relationships and renames, drawn over the boxes' edges.
  for (d = 1; d <= ndb; d++) {
    db = dbname[d]
    for (i = 1; i <= ntab[db]; i++) {
      k = db SUBSEP tname[db, i]
      if (!(k in bx)) continue
      if ((k in renamed) && ((renamed[k]) in bx)) {
        ok = renamed[k]
        printf "<path d=\"M%d %d C%d %d %d %d %d %d\" fill=\"none\" stroke=\"#9a6700\" stroke-width=\"1.5\" stroke-dasharray=\"4 3\"/>\n", bx[ok] + BOX, by[ok] + 15, bx[ok] + BOX + 12, by[ok] + 15, bx[k] - 12, by[k] + 15, bx[k] - 4, by[k] + 15
        printf "<path d=\"M%d %d l-6 -4 v8 z\" fill=\"#9a6700\"/>\n", bx[k], by[k] + 15
      }
      for (j = 1; j <= ncol[k]; j++) {
        ck = k SUBSEP cname[k, j]
        if (cstate[ck] == "gone" || !(ck in cref)) continue
        rt = cref[ck]; rc = cref[ck]; sub(/\..*$/, "", rt)
        if (rc ~ /\./) sub(/^[^.]*\./, "", rc); else rc = ""
        rk = db SUBSEP rt
        if (!(rk in bx) || rk == k) continue
        sy = by[rk] + HEAD / 2
        if (rc != "" && ((rk SUBSEP rc) in rowy)) sy = rowy[rk SUBSEP rc]
        ey = rowy[ck]
        sx = bx[rk] + BOX; ex = bx[k]
        if (sx > ex) { sx = bx[rk]; ex = bx[k] + BOX }
        colour = "#8c959f"; dash = ""
        if (cstate[ck] == "added" || tstate[k] == "new") colour = "#1a7f37"
        if (cstate[ck] == "removed" || tstate[k] == "removed" || tstate[rk] == "removed") { colour = "#cf222e"; dash = " stroke-dasharray=\"6 4\"" }
        dir = (ex >= sx) ? 1 : -1
        bend = (ex - sx) * dir / 2
        if (bend < 30) bend = 30
        printf "<path d=\"M%d %d C%d %d %d %d %d %d\" fill=\"none\" stroke=\"%s\" stroke-width=\"1.5\"%s/>\n", sx, sy, sx + dir * bend, sy, ex - dir * bend, ey, ex, ey, colour, dash
        printf "<line x1=\"%d\" y1=\"%d\" x2=\"%d\" y2=\"%d\" stroke=\"%s\" stroke-width=\"1.5\"/>\n", sx + dir * 6, sy - 6, sx + dir * 6, sy + 6, colour
        printf "<path d=\"M%d %d L%d %d M%d %d L%d %d M%d %d L%d %d\" fill=\"none\" stroke=\"%s\" stroke-width=\"1.5\"/>\n", ex - dir * 10, ey, ex, ey - 6, ex - dir * 10, ey, ex, ey, ex - dir * 10, ey, ex, ey + 6, colour
      }
    }
  }
  printf "</svg>\n"
}
