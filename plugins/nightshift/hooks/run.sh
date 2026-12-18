#!/bin/sh
# run.sh <host> <hook> — the one entry every host's hook manifest calls: the core's hook, through
# the plugin's launcher, with the payload on stdin and the reply on stdout.
case "$0" in
  */*) ns_hooks="${0%/*}" ;;
  *) ns_hooks=. ;;
esac
exec "$ns_hooks/../runtime/ns" hook "$@"
