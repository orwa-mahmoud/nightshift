#!/usr/bin/env bash
# Translate the native hook response for a conversation explicitly started by ns-agy.
set -u

event="${1-}"
pass() {
  if [ "$event" = stop ]; then printf '{"decision":"stop"}\n'; else printf '{}\n'; fi
  exit 0
}
command -v jq >/dev/null 2>&1 || pass
here="$(cd -P "${BASH_SOURCE[0]%/*}" && pwd)" || pass
payload="$(cat)"
root="$(jq -er '.workspacePaths | select(length == 1) | .[0] | strings | select(startswith("/"))' <<<"$payload")" || pass
sid="$(jq -er '.conversationId | strings | select(test("^[a-fA-F0-9-]{36}$"))' <<<"$payload")" || pass
cd -P "$root" || pass
project="$PWD"
ns="$project/.nightshift"
[ -d "$ns" ] && [ ! -L "$ns" ] || pass

# shellcheck source=/dev/null
. "$here/../lib/lib.sh"
[ "$(ns_state_kind "$project")" = current ] || pass

bind_or_stop() {
  [ -n "$1" ] || return 1
  local state token prompt saved armed stop punch open prior marker
  export NIGHTSHIFT_RUN="$1"
  ns_layout_set armed "$ns" armed
  ns_layout_set stop "$ns" stop
  ns_layout_set punch "$ns" punch-list
  state="${armed%/*}/antigravity"
  [ -f "$armed" ] && [ ! -L "$armed" ] && [ -d "$state" ] && [ ! -L "$state" ] || return 1
  [ -f "$state/token" ] && [ ! -L "$state/token" ] || return 1
  IFS= read -r token <"$state/token" || return 1
  [ -n "$token" ] || return 1
  IFS= read -r marker <"$armed" || return 1
  [ "$marker" = "$token" ] || return 1
  saved=""
  if [ -f "$state/conversation" ] && [ ! -L "$state/conversation" ]; then
    IFS= read -r saved <"$state/conversation" || return 1
  fi

  if [ "$event" = bind ]; then
    [ -z "$saved" ] || return 1
    prompt="$(jq -er '.lastUserInput | strings' <<<"$payload")" || return 1
    case "$prompt" in "Nightshift launch $token"$'\n'*) ;; *) return 1 ;; esac
    (umask 077; set -C; printf '%s\n' "$sid" >"$state/conversation") 2>/dev/null || return 1
    jq -cn --arg run "$1" --arg punch "$punch" '{
      injectSteps:[{systemMessage:{systemMessage:
        ("Nightshift verified this managed CLI invocation for run " + $run + ". Work only the pre-approved items in " + $punch + ". The run is already armed. Use the managed instructions in the nightshift-shift skill.")
      }}]
    }'
    return
  fi

  [ "$saved" = "$sid" ] || return 1
  jq -e '.fullyIdle == true and .terminationReason == "model_stop"' <<<"$payload" >/dev/null || return 1
  [ ! -e "$stop" ] && [ ! -L "$stop" ] && [ -f "$punch" ] && [ ! -L "$punch" ] || return 1
  open="$(ns_open_boxes "$punch")" || return 1
  [ "$open" -gt 0 ] || return 1
  # Give the model one reminder per distinct remaining-item count. A stalled item leaves a receipt.
  prior=""
  if [ -f "$state/reminder" ] && [ ! -L "$state/reminder" ]; then
    IFS= read -r prior <"$state/reminder" || return 1
  fi
  [ "$open" != "$prior" ] || return 1
  printf '%s\n' "$open" >"$state/reminder.$$" &&
    mv -f "$state/reminder.$$" "$state/reminder" || return 1
  jq -cn '{decision:"continue",reason:"Nightshift still has approved items open. Continue from the punch list if you can verify the next item. If blocked or awaiting approval, record it in the receipt and leave the item open."}'
}

case "$event" in bind | stop) ;; *) pass ;; esac
while IFS= read -r run; do
  if bind_or_stop "$run"; then
    exit 0
  fi
done <<RUNS
$(ns_layout_runs "$ns")
RUNS
pass
