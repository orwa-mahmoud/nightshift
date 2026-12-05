# The tail of a Cursor transcript or stream-json log. Exit 0 when it ends at a usage limit:
# a line that names one, with no later user turn. A user turn that is not itself the limit
# clears it. Exit 1 otherwise.
{
  sub(/\r$/, "", $0)
  limit = tolower($0) ~ /usage[ _-]limit/
  user = $0 ~ /[^\\]"role"[[:space:]]*:[[:space:]]*"user"/ || $0 ~ /[^\\]"type"[[:space:]]*:[[:space:]]*"user"/
  if (user && !limit) mark = 0
  else if (limit) mark = 1
}
END { exit mark == 1 ? 0 : 1 }
