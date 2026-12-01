#!/usr/bin/env bash
# prelude.sh — the start every shared hook shares. Sourced by hooks/<hook>.sh after run.sh loaded
# the host descriptor; NS_HOOK_STOP=1 marks a stop hook.
#
# Hosts fire every registered hook on every event. When the host named the project and that site
# has no armed shift, leave before loading the library or reading stdin: a cold site costs one
# layout lookup. A stop hook releases in the host's own words; any other hook stays silent. An open
# plan room holds whether or not a shift is armed, so it keeps the other hooks in. With no project
# named, the payload cwd is the locator, so the hook reads on. Revival workers always stay in.
: "${NS_HOST:?nightshift: run this hook through hooks/run.sh <host> <hook>}"
_ns_hooks="${BASH_SOURCE[0]%/*}/.."

if [ "${NIGHTSHIFT_REVIVAL:-}" != "1" ]; then
  _ns_cold=""
  for _ns_name in $NS_HOST_PROJECT_ENV; do
    if [ -n "${!_ns_name:-}" ]; then
      _ns_cold="${!_ns_name}"
      break
    fi
  done
  if [ -n "$_ns_cold" ] && [ ! -e "$_ns_cold/.nightshift-link" ] && [ ! -L "$_ns_cold/.nightshift-link" ]; then
    # shellcheck source=plugins/nightshift/lib/layout.sh
    . "$_ns_hooks/../lib/layout.sh"
    if ! ns_layout_live "$_ns_cold/.nightshift"; then
      if [ "${NS_HOOK_STOP:-0}" = 1 ]; then
        [ -z "$NS_HOST_RELEASE" ] || printf '%s\n' "$NS_HOST_RELEASE"
        exit 0
      fi
      declare _ns_plan
      ns_layout_set _ns_plan "$_ns_cold/.nightshift" plan-room
      [ -f "$_ns_plan" ] || exit 0
      unset _ns_plan
    fi
  fi
  unset _ns_cold _ns_name
fi

# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_ns_hooks/../lib/lib.sh" # pure-bash path: no dirname, so a hostile PATH cannot unsource the helpers
ns_copy_serves_host "$_ns_hooks/.." "$NS_HOST" || {
  [ "${NS_HOOK_STOP:-0}" != 1 ] || [ -z "$NS_HOST_RELEASE" ] || printf '%s\n' "$NS_HOST_RELEASE"
  exit 0
}
# shellcheck source=plugins/nightshift/hooks/shared/hook-io.sh
. "$_ns_hooks/shared/hook-io.sh"
# shellcheck disable=SC2034 # read by the hook that sourced this file
NS_PLUGIN_DIR="$(cd -P "$_ns_hooks/.." >/dev/null 2>&1 && pwd -P)" || NS_PLUGIN_DIR="$_ns_hooks/.."
