#!/usr/bin/env bash
# run.sh <host> <hook> [payload] — the one entry every host's hook manifest calls. It loads
# hosts/<host>.sh, which holds everything that differs between hosts, and runs the shared hook
# hooks/<hook>.sh in this same shell.
set -u

_ns_hooks="${BASH_SOURCE[0]%/*}"; [ "$_ns_hooks" != "${BASH_SOURCE[0]}" ] || _ns_hooks=.
_ns_host="${1:-}"
_ns_hook="${2:-}"
case "$_ns_host" in
  '' | *[!a-z0-9-]*) _ns_host="" ;;
esac
case "$_ns_hook" in
  '' | run | *[!a-z-]*) _ns_hook="" ;;
esac
if [ -z "$_ns_host" ] || [ ! -f "$_ns_hooks/../hosts/$_ns_host.sh" ]; then
  printf 'nightshift: hooks/run.sh has no host named "%s" (expected a file in hosts/)\n' "${1:-}" >&2
  exit 2
fi
if [ -z "$_ns_hook" ] || [ ! -f "$_ns_hooks/$_ns_hook.sh" ]; then
  printf 'nightshift: hooks/run.sh has no hook named "%s" for %s\n' "${2:-}" "$_ns_host" >&2
  exit 2
fi
shift 2

# shellcheck source=plugins/nightshift/hosts/claude.sh
. "$_ns_hooks/../hosts/$_ns_host.sh"
# shellcheck source=plugins/nightshift/hooks/hardhat.sh
. "$_ns_hooks/$_ns_hook.sh"
