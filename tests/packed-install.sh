#!/bin/sh
# packed-install.sh — install a packaged release in clean Linux containers, with no network.
#
#   tests/packed-install.sh <release folder> [<core of another version>]
#
# <release folder> is what `node app/tools/package.ts --out <folder>` wrote for the containers'
# CPU. Each check runs tests/packed-install/in-container.sh in a fresh container that mounts the
# release read-only and has no network, so nothing is fetched from npm or GitHub:
#
#   npm        nightshift-agents installed with npm alone, on glibc and on musl
#   native     the native archive unpacked on images with no Node, glibc and musl
#   channels   one workspace worked through the native install and the npm app
#   versions   the same with the native install on <core of another version>, when given
#
# Needs docker. Exit 0 when every container's checks pass.
set -eu

[ $# -ge 1 ] || {
  printf 'usage: packed-install.sh <release folder> [<core of another version>]\n' >&2
  exit 2
}
release="$(cd "$1" && pwd)"
here="$(cd "$(dirname "$0")" && pwd)"

NODE_GLIBC=node:22-bookworm-slim
NODE_MUSL=node:22-alpine
NODE_GIT=node:22-bookworm
BARE_GLIBC=debian:bookworm-slim
BARE_MUSL=alpine:latest

case "$(docker info --format '{{.Architecture}}')" in
  aarch64 | arm64) cpu=arm64 ;;
  x86_64 | amd64) cpu=x64 ;;
  *)
    printf 'packed-install: no core is published for the CPU docker runs\n' >&2
    exit 1
    ;;
esac

# The core of another version, at /other-core in every container; an empty file when none is given.
other=/dev/null
if [ $# -ge 2 ]; then
  other="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
fi

logs="$(mktemp -d "${TMPDIR:-/tmp}/packed-install.XXXXXX")"
trap 'rm -rf "$logs"' EXIT
count=0

# check <image> <in-container arguments…> — one clean container, beside the others. Its output
# is shown whole once it ends.
check() {
  count=$((count + 1))
  (
    image="$1"
    shift
    printf '== %s: %s\n' "$image" "$*"
    rc=0
    docker run --rm --network none -v "$release":/release:ro -v "$here/packed-install":/tests:ro \
      -v "$other":/other-core:ro "$image" sh /tests/in-container.sh "$@" || rc=$?
    printf '%s\n' "$rc" >"$logs/$count.rc"
  ) >"$logs/$count.log" 2>&1 &
}

check "$NODE_GLIBC" npm "linux-$cpu-gnu"
check "$NODE_MUSL" npm "linux-$cpu-musl"
check "$BARE_GLIBC" native
check "$BARE_MUSL" native
check "$NODE_GIT" channels
if [ "$other" != /dev/null ]; then
  check "$NODE_GIT" versions /other-core
fi
wait

failed=0
at=0
while [ "$at" -lt "$count" ]; do
  at=$((at + 1))
  cat "$logs/$at.log"
  # A check that wrote no status did not end.
  [ "$(cat "$logs/$at.rc" 2>/dev/null)" = 0 ] || failed=$((failed + 1))
done
if [ "$failed" -ne 0 ]; then
  printf 'packed-install: %s of %s containers failed\n' "$failed" "$count" >&2
  exit 1
fi
printf 'packed-install: every container passed\n'
