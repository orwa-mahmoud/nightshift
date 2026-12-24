#!/bin/sh
# release-dry-run.sh — every release the workflow can run, against a folder instead of GitHub and
# npm, so nothing leaves the computer.
#
#   tests/release-dry-run.sh <binaries folder> <target>[,<target>…]
#
# <binaries folder> holds one built core per target, named ns-<target>[.exe]; the screens are built
# (npm run build in app/). It runs app/tools/release.ts as the workflow does and checks what each
# release publishes and what it leaves alone:
#
#   a core release alone, an app release alone, a plugin release alone, and all three in order;
#   a target that failed to build; a publish interrupted part way, then run again; a published
#   file whose content changed.
#
# With docker and a linux target for its CPU, the combined release is then installed in clean
# containers by tests/packed-install.sh. Exit 0 when every check holds.
set -eu

[ $# -eq 2 ] || {
  printf 'usage: release-dry-run.sh <binaries folder> <target>[,<target>…]\n' >&2
  exit 2
}
binaries="$(cd "$1" && pwd)"
targets="$2"
repo="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/nightshift-release.XXXXXX")"
trap 'rm -rf "$work"' EXIT
checks=0

ok() {
  checks=$((checks + 1))
  printf 'ok %s %s\n' "$checks" "$1"
}

fail() {
  printf 'not ok: %s\n' "$1" >&2
  [ $# -lt 2 ] || printf '%s\n' "$2" >&2
  exit 1
}

# release <remote> <arguments…> — the release tool against a folder remote; its output in $out.
# The remote takes at most $writes writes when that is set, as a publish cut off part way would, and
# shows a package only $lag looks after it took it.
writes=""
lag=""
release() {
  remote="$1"
  shift
  out="$(cd "$repo/app" && NIGHTSHIFT_RELEASE_FOLDER_WRITES="${writes:-Infinity}" NIGHTSHIFT_RELEASE_FOLDER_LAG="${lag:-0}" \
    node tools/release.ts "$@" --remote "folder:$remote" 2>&1)"
}

# held <remote> — every file the remote holds, one per line.
held() {
  [ -d "$1" ] || return 0
  (cd "$1" && find . -type f | sort)
}

pin_path=plugins/nightshift/runtime/core-release.tsv
core="$(cat "$repo/core/version.txt")"
plugin="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$repo/plugins/nightshift/.claude-plugin/plugin.json" | head -n1)"
app="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$repo/app/package.json" | head -n1)"
printf 'core %s, plugin %s, app %s\n' "$core" "$plugin" "$app"

# A core release alone.
r="$work/core-only"
release "$r" core --binaries "$binaries" --targets "$targets"
[ -z "$(held "$r")" ] || fail "a dry run wrote to the remote" "$(held "$r")"
ok "without --publish a core release writes nothing"
release "$r" core --binaries "$binaries" --targets "$targets" --publish || fail "the core release failed" "$out"
for target in $(printf '%s' "$targets" | tr ',' ' '); do
  asset="ns-$target"
  case "$target" in windows-*) asset="$asset.exe" ;; esac
  cmp "$binaries/$asset" "$r/releases/core-v$core/$asset" || fail "the release asset $asset is not the built core"
  grep -q "  $asset\$" "$r/releases/core-v$core/SHA256SUMS" || fail "SHA256SUMS does not list $asset"
done
ok "a core release publishes each built core as it is, with its checksum"
[ -z "$(held "$r" | grep -E "/releases/(v|app-v)|/nightshift-(ui|agents)-" || true)" ] || fail "a core release published another component" "$(held "$r")"
ok "a core release publishes no plugin and no screens"
pin="$r/pulls/release/pin-core-$core/$pin_path"
[ -f "$pin" ] || fail "the core release proposed no pin" "$out"
grep -q "^version	$core\$" "$pin" || fail "the proposed pin does not name core $core"
ok "a verified core release proposes the plugin's pin"
grep -qF "\"core-v$core\"" "$r/releases/published.json" || fail "the finished core release is still a draft" "$out"
ok "a finished core release is published"
release "$r" core --binaries "$binaries" --targets "$targets" --publish || fail "a second run of the same release failed" "$out"
! printf '%s\n' "$out" | grep -q '^  published' || fail "a second run published again" "$out"
ok "running a finished core release again publishes nothing"

# A target that failed to build.
r="$work/failed-target"
mkdir -p "$work/partial"
first="${targets%%,*}"
for file in "$binaries"/ns-*; do
  case "$(basename "$file")" in "ns-$first" | "ns-$first.exe") ;; *) cp "$file" "$work/partial/" ;; esac
done
if release "$r" core --binaries "$work/partial" --targets "$targets" --publish; then
  fail "a release with a missing target published" "$out"
fi
[ -z "$(held "$r")" ] || fail "a release with a missing target wrote to the remote" "$(held "$r")"
ok "a target that failed to build stops the release before anything is published"

# A publish interrupted part way, then run again.
r="$work/interrupted"
writes=3
if release "$r" core --binaries "$binaries" --targets "$targets" --publish; then
  fail "an interrupted publish reported success" "$out"
fi
writes=""
[ ! -d "$r/pulls" ] || fail "an interrupted publish proposed a pin"
[ "$(held "$r" | wc -l | tr -d ' ')" -eq 3 ] || fail "the interruption did not leave three files" "$(held "$r")"
[ ! -e "$r/releases/published.json" ] || fail "an interrupted release is no draft any more"
ok "an interrupted publish proposes no pin and leaves the release a draft"
release "$r" core --binaries "$binaries" --targets "$targets" --publish || fail "the retry failed" "$out"
[ "$(printf '%s\n' "$out" | grep -c '^  kept')" -eq 3 ] || fail "the retry did not keep the three published files" "$out"
[ -f "$r/pulls/release/pin-core-$core/$pin_path" ] || fail "the retry proposed no pin" "$out"
[ "$(held "$r")" = "$(held "$work/core-only")" ] || fail "the retried release differs from an uninterrupted one"
ok "the retry keeps what was published, publishes the rest and proposes the pin"

# npm shows a package some looks after it took it.
r="$work/late-registry"
lag=2
release "$r" core --binaries "$binaries" --targets "$targets" --publish || fail "a package npm was late to show failed the release" "$out"
[ -f "$r/pulls/release/pin-core-$core/$pin_path" ] || fail "a late registry left no pin" "$out"
ok "a package npm is late to show is waited for"
lag=9
if release "$work/lost-package" core --binaries "$binaries" --targets "$targets" --publish; then
  fail "a package npm never showed passed" "$out"
fi
[ ! -d "$work/lost-package/pulls" ] || fail "a package npm never showed was pinned"
lag=""
ok "a package npm never shows stops before the pin"

# A published file whose content changed.
printf 'changed\n' >"$r/releases/core-v$core/contract.txt"
if release "$r" core --binaries "$binaries" --targets "$targets" --publish; then
  fail "a release over a different published file succeeded" "$out"
fi
printf '%s\n' "$out" | grep -q 'never replaced' || fail "the clash is not explained" "$out"
ok "a published file with other content stops the release"

# An app release alone.
r="$work/app-only"
release "$r" app --publish || fail "the app release failed" "$out"
archive="$r/releases/app-v$app/nightshift-ui-$app.tar.gz"
[ -f "$archive" ] && [ -f "$archive.sha256" ] && [ -f "$r/npm/nightshift-ui-$app.tgz" ] || fail "the app release is incomplete" "$(held "$r")"
[ "$(held "$r" | grep -vc '^./pulls/\|^./releases/published.json')" -eq 4 ] || fail "an app release published more than the screens" "$(held "$r")"
grep -q '"contract-' "$r/npm/dist-tags.json" || fail "the screens carry no contract tag"
ok "an app release publishes the screens, their checksum and their contract tag, and nothing else"
named="$r/pulls/release/screens-$app/plugins/nightshift/runtime/ui-release.tsv"
[ -f "$named" ] || fail "the app release did not name its screens in the plugin" "$out"
digest="$(sed -n '1s/ .*//p' "$archive.sha256")"
grep -q "^version	$app\$" "$named" || fail "the plugin would name another version of the screens" "$(cat "$named")"
grep -q "^sha256	$digest\$" "$named" || fail "the plugin would name another archive of the screens" "$(cat "$named")"
ok "a verified app release proposes the plugin's screens"
release "$r" app --publish || fail "a second run of the same app release failed" "$out"
! printf '%s\n' "$out" | grep -q '^  published' || fail "a second app run published again" "$out"
ok "running a finished app release again publishes nothing"

# Screens for another contract in a line that is already published.
r="$work/other-contract"
mkdir -p "$work/older/package/dist" "$r/npm"
older="${app%.*}.999"
printf '{"name":"nightshift-ui","version":"%s"}\n' "$older" >"$work/older/package/package.json"
printf '{"version":"%s","contract":"another"}\n' "$older" >"$work/older/package/dist/manifest.json"
tar -czf "$r/npm/nightshift-ui-$older.tgz" -C "$work/older" package
printf '{"nightshift-ui":{"latest":"%s"}}\n' "$older" >"$r/npm/dist-tags.json"
before="$(held "$r")"
if release "$r" app --publish; then
  fail "screens for another contract were published in the same line" "$out"
fi
printf '%s\n' "$out" | grep -q 'Release-As: ' || fail "the refusal does not say which version to take" "$out"
[ "$(held "$r")" = "$before" ] || fail "a refused app release wrote to the remote" "$(held "$r")"
ok "screens for another contract are refused in a line already published"

# All three, in the workflow's order: the core, its pin, the screens, the plugin.
r="$work/combined"
release "$r" core --binaries "$binaries" --targets "$targets" --publish || fail "the core release failed" "$out"
pin="$r/pulls/release/pin-core-$core/$pin_path"
if release "$r" plugin --targets "$targets" --pin-file "$pin" --publish; then
  fail "the plugin shipped with no screens published for its core" "$out"
fi
ok "a plugin release waits for screens that fit its core"
release "$r" app --publish || fail "the app release failed" "$out"
before="$(held "$r")"
release "$r" plugin --targets "$targets" --pin-file "$pin" || fail "the plugin dry run failed" "$out"
[ "$(held "$r")" = "$before" ] || fail "a plugin dry run wrote to the remote"
release "$r" plugin --targets "$targets" --pin-file "$pin" --publish || fail "the plugin release failed" "$out"
agents="$r/npm/nightshift-agents-$plugin.tgz"
[ -f "$agents" ] || fail "the plugin release published no nightshift-agents" "$(held "$r")"
manifest="$(tar -xzOf "$agents" package/package.json)"
printf '%s' "$manifest" | grep -q "\"nightshift-core-[a-z0-9-]*\": \"$core\"" || fail "nightshift-agents does not pin core $core" "$manifest"
printf '%s' "$manifest" | grep -qF "\"nightshift-ui\": \"~$app\"" || fail "nightshift-agents does not take the screens of its line" "$manifest"
tar -xzOf "$agents" package/plugin/runtime/core-release.tsv | cmp - "$pin" || fail "nightshift-agents does not carry the proposed pin"
for target in $(printf '%s' "$targets" | tr ',' ' '); do
  [ -f "$r/releases/v$plugin/nightshift-$plugin-$target.tar.gz" ] || fail "no native archive for $target" "$(held "$r")"
done
ok "a plugin release ships the pinned cores and the screens that fit them"
release "$r" plugin --targets "$targets" --pin-file "$pin" --publish || fail "a second plugin release run failed" "$out"
! printf '%s\n' "$out" | grep -q '^  published' || fail "a second plugin run published again" "$out"
ok "running a finished plugin release again publishes nothing"
for tag in "core-v$core" "app-v$app" "v$plugin"; do
  grep -qF "\"$tag\"" "$r/releases/published.json" || fail "the release $tag is still a draft" "$(cat "$r/releases/published.json")"
done
ok "each finished release is published"
printf '\nThe combined release holds:\n%s\n' "$(held "$r")"

# The combined release, installed in clean containers.
case "$(docker info --format '{{.Architecture}}' 2>/dev/null || true)" in
  aarch64 | arm64) container_target="linux-arm64" ;;
  x86_64 | amd64) container_target="linux-x64" ;;
  *) container_target="" ;;
esac
case ",$targets," in
  *",$container_target,"*)
    mkdir -p "$work/view/native"
    cp -R "$r/npm" "$work/view/npm"
    cp "$r/releases/v$plugin/nightshift-$plugin-$container_target.tar.gz" "$work/view/native/"
    "$repo/tests/packed-install.sh" "$work/view"
    ok "the combined release installs in clean containers"
    ;;
  *) printf 'skipped: the container install needs docker and a %s target\n' "${container_target:-linux}" ;;
esac
printf 'release-dry-run: %s checks passed\n' "$checks"
