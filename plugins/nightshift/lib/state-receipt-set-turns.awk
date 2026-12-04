# Give one session the Cursor turns that cover it. -v cp is checkpoint=<generation>:<mark>,
# -v turns is the turn values separated by spaces. -v model, when set, fills a cursor host
# that was recorded before the worker's model was known.
{
  n = split($0, f, " ")
  hit = 0
  for (i = 8; i <= n; i++) if (f[i] == cp) hit = 1
  if (!hit) { print; next }
  out = f[1]
  stamped = 0
  for (i = 2; i <= n; i++) {
    if (i >= 8 && f[i] ~ /^(turn|with)=/) continue
    piece = f[i]
    if (model != "" && i >= 8 && index(piece, "host=") == 1) {
      piece = stamp_host(piece)
      stamped = 1
    }
    out = out " " piece
  }
  if (model != "" && stamped == 0) out = out " host=cursor/" model
  m = split(turns, t, " ")
  for (i = 1; i <= m; i++) out = out " turn=" t[i]
  print out
}

function stamp_host(field,    rest, n, i, one, built) {
  rest = substr(field, 6)
  n = split(rest, p, "+")
  built = "host="
  for (i = 1; i <= n; i++) {
    one = p[i]
    if (one == "cursor" || one == "cursor/-" || one == "cursor/unknown" || one == "cursor/")
      one = "cursor/" model
    built = built (i == 1 ? "" : "+") one
  }
  return built
}
