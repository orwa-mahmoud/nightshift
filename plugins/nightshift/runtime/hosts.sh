#!/usr/bin/env bash
# hosts.sh — which host CLIs are installed, and the models they offer.
#
#   hosts.sh [<host>]
#
# One block per supported host, or only the named host's block. installed is yes or
# "not installed". signed-in is yes, no, or unknown where the CLI cannot say. A model
# line is an id the CLI lists; a CLI with no list, or an empty list, is one line:
# model default.
# The probes are a version, a sign-in status, and a model list. No prompt is passed.
#
# Exit: 0 printed · 1 usage
set -u

_here="${BASH_SOURCE[0]%/*}"
[ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

if [ $# -gt 0 ]; then
  case "$1" in
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 1
      ;;
  esac
  if [ $# -eq 1 ] && ns_host_known "$1"; then
    ns_hosts_one "$1"
    exit 0
  fi
  printf 'hosts: unknown argument: %s\n' "$1" >&2
  exit 1
fi

ns_hosts_report
exit 0
