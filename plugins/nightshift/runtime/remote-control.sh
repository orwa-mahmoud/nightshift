#!/usr/bin/env bash
# remote-control.sh — read, or turn on, Remote Control for every Claude Code session.
#
#   remote-control.sh [--on]
#
# The setting is remoteControlAtStartup in the owner's Claude Code user settings. With no flag it
# prints `ok remote-control on <file>` or `ok remote-control off <file>`. With --on it sets the key
# to true and keeps every other byte of the file: the value is flipped in place when the key is
# there, and added as the object's first member when it is not. A missing file is created. The
# result must read back as a JSON object with the key true, or the file is put back as it was.
#
# Exit: 0 on or set · 1 usage · 2 refused, with a repair line
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

NS_RC_KEY=remoteControlAtStartup
NS_RC_TOGGLE='The /config toggle "Enable Remote Control for all sessions"'

refuse() { # <detail>
  printf 'refuse remote-control %s\n' "$1"
  printf 'repair %s does the same.\n' "$NS_RC_TOGGLE"
  exit 2
}

# The key's value as the JSON tool reads it: true, false, absent, or not-object. Status 1 when the
# text does not parse.
rc_value() { # <file>
  local tool
  tool="$(ns_policy_json_tool)" || return 2
  if [ "$tool" = jq ]; then
    jq -r --arg k "$NS_RC_KEY" '
      if type != "object" then "not-object"
      elif has($k) | not then "absent"
      elif .[$k] == true then "true"
      elif .[$k] == false then "false"
      else "other" end' "$1" 2>/dev/null
  else
    python3 -I -c '
import json, sys
try:
    d = json.load(open(sys.argv[1], encoding="utf-8"))
except Exception:
    sys.exit(1)
k = sys.argv[2]
if not isinstance(d, dict): print("not-object")
elif k not in d: print("absent")
elif d[k] is True: print("true")
elif d[k] is False: print("false")
else: print("other")' "$1" "$NS_RC_KEY"
  fi
}

ON=0
case "${1:-}" in
  '') ;;
  --on) ON=1 ;;
  *)
    printf 'remote-control: usage: remote-control [--on]\n' >&2
    exit 1
    ;;
esac
[ $# -le 1 ] || { printf 'remote-control: usage: remote-control [--on]\n' >&2; exit 1; }

ns_policy_json_tool >/dev/null || refuse "needs jq or python3 to check the settings file"
FILE="$(ns_claude_user_settings)"

STATE=absent
if [ -e "$FILE" ]; then
  [ -f "$FILE" ] && [ -r "$FILE" ] || refuse "$FILE is not a readable file; left as it was"
  STATE="$(rc_value "$FILE")" || refuse "$FILE is not valid JSON; left as it was"
fi
case "$STATE" in
  not-object) refuse "$FILE is not a JSON object; left as it was" ;;
  other) refuse "$NS_RC_KEY in $FILE is not true or false; left as it was" ;;
esac

if [ "$STATE" = true ]; then
  printf 'ok remote-control on %s\n' "$FILE"
  exit 0
fi
if [ "$ON" -eq 0 ]; then
  printf 'ok remote-control off %s\n' "$FILE"
  exit 0
fi

if [ ! -e "$FILE" ]; then
  mkdir -p "${FILE%/*}" 2>/dev/null || refuse "cannot create the folder of $FILE"
  printf '{\n  "%s": true\n}\n' "$NS_RC_KEY" >"$FILE" 2>/dev/null || refuse "cannot write $FILE"
  [ "$(rc_value "$FILE")" = true ] || { rm -f "$FILE"; refuse "could not write $FILE as JSON"; }
  printf 'ok remote-control set in %s; it takes effect in the next session you start\n' "$FILE"
  exit 0
fi

ORIGINAL="$(cat "$FILE"; printf x)" || refuse "cannot read $FILE"
ORIGINAL="${ORIGINAL%x}"
NS_RC_FALSE_RE="\"$NS_RC_KEY\"[[:space:]]*:[[:space:]]*false"
NS_RC_EMPTY_RE='^[[:space:]]*\{[[:space:]]*\}'
NS_RC_MEMBER="\"$NS_RC_KEY\": true"
UPDATED=""
if [ "$STATE" = false ] && [[ "$ORIGINAL" =~ $NS_RC_FALSE_RE ]]; then
  # Flip the key's own false where it stands; the read-back below confirms it was the key's value.
  found="${BASH_REMATCH[0]}"
  with="${found%false}true"
  UPDATED="${ORIGINAL/"$found"/$with}"
elif [ "$STATE" = absent ] && [[ "$ORIGINAL" =~ $NS_RC_EMPTY_RE ]]; then
  found="${BASH_REMATCH[0]}"
  with="{"$'\n'"  $NS_RC_MEMBER"$'\n'"}"
  UPDATED="${ORIGINAL/"$found"/$with}"
elif [ "$STATE" = absent ]; then
  # The first member, so no comma has to follow one already there. The text parsed as an object,
  # so its first brace opens it.
  with="{"$'\n'"  $NS_RC_MEMBER,"
  UPDATED="${ORIGINAL/\{/$with}"
fi
[ -n "$UPDATED" ] && [ "$UPDATED" != "$ORIGINAL" ] || refuse "could not place $NS_RC_KEY in $FILE; left as it was"

# Write through the path, so a linked settings file stays linked and keeps its mode.
printf '%s' "$UPDATED" >"$FILE" 2>/dev/null || refuse "cannot write $FILE"
if [ "$(rc_value "$FILE")" != true ]; then
  printf '%s' "$ORIGINAL" >"$FILE"
  refuse "$FILE did not read back with $NS_RC_KEY true; put back as it was"
fi
printf 'ok remote-control set in %s; it takes effect in the next session you start\n' "$FILE"
