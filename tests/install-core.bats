#!/usr/bin/env bats
# The core a marketplace copy runs: runtime/install-core puts the pinned, verified core in the
# per-user store, and the launcher finds it there. Every case works on a copy of the plugin folder
# outside the checkout, so no checkout build can stand in for the installed core, and downloads
# come from a local mirror.

load helpers

setup() {
  T="$BATS_TEST_TMPDIR"
  PKG="$T/pkg/nightshift"
  mkdir -p "$T/pkg" "$T/home" "$T/mirror"
  cp -R "$BATS_TEST_DIRNAME/../plugins/nightshift" "$PKG"
  rm -rf "$PKG/bin"
  CORE="$(core_bin)"
  VERSION="$("$CORE" version)"
  PLATFORM="$(ns_root="$PKG" && . "$PKG/runtime/core-release.sh" && ns_platform)"
  export HOME="$T/home"
  unset XDG_DATA_HOME
  export NIGHTSHIFT_CORE_MIRROR="file://$T/mirror/v{version}"
  STORE="$HOME/.local/share/nightshift/core"
}

sha() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# publish <version> <file> — put <file> in the mirror as this platform's asset for <version> and
# pin its digest in the packaged copy's release manifest.
publish() {
  mkdir -p "$T/mirror/v$1"
  cp "$2" "$T/mirror/v$1/ns-$PLATFORM"
  {
    printf 'version\t%s\n' "$1"
    printf 'source\thttps://example.invalid/v{version}\n'
    printf 'asset\t%s\tns-%s\t%s\n' "$PLATFORM" "$PLATFORM" "$(sha "$2")"
  } >"$PKG/runtime/core-release.tsv"
}

# A stand-in core that reports <version>, for a second release.
stand_in() {
  printf '#!/bin/sh\n[ "$1" = version ] && echo %s\n' "$1" >"$T/stand-in-$1"
  chmod 755 "$T/stand-in-$1"
  printf '%s' "$T/stand-in-$1"
}

@test "ns install-core fetches the pinned core into the store, and the launcher runs it" {
  publish "$VERSION" "$CORE"
  run "$PKG/runtime/ns" install-core
  [ "$status" -eq 0 ]
  [[ "$output" == "installed core $VERSION for $PLATFORM at $STORE/$VERSION/$PLATFORM/ns" ]] || false
  cmp "$CORE" "$STORE/$VERSION/$PLATFORM/ns"
  run "$PKG/runtime/ns" version
  [ "$status" -eq 0 ]
  [ "$output" = "$VERSION" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "an installed core is kept as it is, and --check says so" {
  publish "$VERSION" "$CORE"
  "$PKG/runtime/install-core" >/dev/null
  before="$(ls -li "$STORE/$VERSION/$PLATFORM/ns")"
  rm -rf "$T/mirror"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 0 ]
  [[ "$output" == *"is installed at"* ]] || false
  [ "$(ls -li "$STORE/$VERSION/$PLATFORM/ns")" = "$before" ]
  run "$PKG/runtime/install-core" --check
  [ "$status" -eq 0 ]
}

@test "--check installs nothing and names the repair" {
  publish "$VERSION" "$CORE"
  run "$PKG/runtime/install-core" --check
  [ "$status" -eq 1 ]
  [[ "$output" == *"is not installed"*"$PKG/runtime/ns\" install-core"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
}

@test "a hook with no core installed names the repair and downloads nothing" {
  publish "$VERSION" "$CORE"
  run "$PKG/hooks/run.sh" claude hardhat </dev/null
  [ "$status" -eq 1 ]
  [[ "$output" == *"not installed"*"$PKG/runtime/ns\" install-core"* ]] || false
  [ ! -e "$STORE" ]
}

@test "any other verb installs the missing core first, then runs" {
  publish "$VERSION" "$CORE"
  run "$PKG/runtime/ns" version
  [ "$status" -eq 0 ]
  [ "${lines[${#lines[@]}-1]}" = "$VERSION" ]
  [ -x "$STORE/$VERSION/$PLATFORM/ns" ]
}

@test "a core that does not match its pinned digest is never run or installed" {
  publish "$VERSION" "$CORE"
  printf 'tampered' >>"$T/mirror/v$VERSION/ns-$PLATFORM"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 1 ]
  [[ "$output" == *"does not match the SHA-256 pinned"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "a download that fails leaves the working version untouched" {
  publish "$VERSION" "$CORE"
  "$PKG/runtime/install-core" >/dev/null
  publish 9.9.9 "$(stand_in 9.9.9)"
  rm "$T/mirror/v9.9.9/ns-$PLATFORM"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 1 ]
  [[ "$output" == *"could not download"*"--from"* ]] || false
  [ ! -e "$STORE/9.9.9" ]
  [ "$("$STORE/$VERSION/$PLATFORM/ns" version)" = "$VERSION" ]
}

@test "an update installs beside the version a running shift still uses" {
  publish "$VERSION" "$CORE"
  "$PKG/runtime/install-core" >/dev/null
  publish 9.9.9 "$(stand_in 9.9.9)"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 0 ]
  [ "$("$PKG/runtime/ns" version)" = 9.9.9 ]
  [ "$("$STORE/$VERSION/$PLATFORM/ns" version)" = "$VERSION" ]
}

@test "a core that reports another version is refused" {
  publish "$VERSION" "$(stand_in 1.0.0-other)"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 1 ]
  [[ "$output" == *"did not report version $VERSION"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
}

@test "a core the system cannot run is refused with the reason" {
  printf 'not a program for this platform\n' >"$T/foreign"
  publish "$VERSION" "$T/foreign"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 1 ]
  [[ "$output" == *"refused to run the core"*"XDG_DATA_HOME"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
}

@test "--from installs the same verified asset with no network, from the file or its folder" {
  publish "$VERSION" "$CORE"
  mv "$T/mirror/v$VERSION" "$T/bundle"
  export NIGHTSHIFT_CORE_MIRROR="file://$T/nowhere"
  run "$PKG/runtime/install-core" --from "$T/bundle"
  [ "$status" -eq 0 ]
  rm -rf "$STORE"
  run "$PKG/runtime/install-core" --from "$T/bundle/ns-$PLATFORM"
  [ "$status" -eq 0 ]
  cmp "$CORE" "$STORE/$VERSION/$PLATFORM/ns"
}

@test "XDG_DATA_HOME moves the store, and the launcher runs the core from there" {
  publish "$VERSION" "$CORE"
  export XDG_DATA_HOME="$T/data"
  "$PKG/runtime/install-core" >/dev/null
  [ -x "$T/data/nightshift/core/$VERSION/$PLATFORM/ns" ]
  [ ! -e "$STORE" ]
  [ "$("$PKG/runtime/ns" version)" = "$VERSION" ]
}

@test "a platform no core is published for is named, with how to build one" {
  publish "$VERSION" "$CORE"
  mkdir -p "$T/fakebin"
  printf '#!/bin/sh\necho Plan9\n' >"$T/fakebin/uname"
  chmod 755 "$T/fakebin/uname"
  PATH="$T/fakebin:$PATH" run "$PKG/runtime/install-core"
  [ "$status" -eq 1 ]
  [[ "$output" == *"no Nightshift core is published for Plan9"*"cargo build --release"* ]] || false
}

@test "a release that publishes no core for this platform says so" {
  publish "$VERSION" "$CORE"
  sed -i.bak '/^asset/d' "$PKG/runtime/core-release.tsv"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 1 ]
  [[ "$output" == *"release $VERSION publishes no core for $PLATFORM"* ]] || false
}

@test "the release manifest runs the plugin's own version" {
  manifest="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/core-release.tsv"
  plugin="$(jq -r .version "$BATS_TEST_DIRNAME/../plugins/nightshift/.claude-plugin/plugin.json")"
  [ "$(awk -F '\t' '$1 == "version" { print $2 }' "$manifest")" = "$plugin" ]
}
