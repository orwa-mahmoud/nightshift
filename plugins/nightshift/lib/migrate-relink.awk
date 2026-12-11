# migrate-relink.awk — every `o` in the file written as `n`, matched as plain text.
#   awk -v o=OLD -v n=NEW -f migrate-relink.awk FILE
{
  out = ""
  rest = $0
  while ((i = index(rest, o)) > 0) {
    out = out substr(rest, 1, i - 1) n
    rest = substr(rest, i + length(o))
  }
  print out rest
}
