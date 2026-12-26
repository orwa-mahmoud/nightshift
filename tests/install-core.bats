#!/usr/bin/env bats
# The core a marketplace copy runs: runtime/install-core puts the pinned, verified core from a file
# in the per-user store, and the launcher finds it there; nothing in the plugin downloads. Every
# case works on a copy of the plugin folder outside the checkout, so no checkout build can stand in
# for the installed core, and each release's files sit in a local folder.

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
  PLUGIN_VERSION="$(jq -r .version "$PKG/.claude-plugin/plugin.json")"
  STORE="$HOME/.local/share/nightshift/core"
}

sha() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# publish <version> <file> — put <file> in the release folder as this platform's asset for
# <version> and pin its digest in the packaged copy's release manifest.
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

@test "ns install-core --from puts the pinned core in the store, and the launcher runs it" {
  publish "$VERSION" "$CORE"
  run "$PKG/runtime/ns" install-core --from "$T/mirror/v$VERSION"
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
  "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION" >/dev/null
  before="$(ls -li "$STORE/$VERSION/$PLATFORM/ns")"
  rm -rf "$T/mirror"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 0 ]
  [[ "$output" == *"is installed at"* ]] || false
  [ "$(ls -li "$STORE/$VERSION/$PLATFORM/ns")" = "$before" ]
  run "$PKG/runtime/install-core" --check
  [ "$status" -eq 0 ]
}

@test "with no file, install-core installs nothing and points to the README" {
  publish "$VERSION" "$CORE"
  for args in "" --check; do
    # shellcheck disable=SC2086
    run "$PKG/runtime/install-core" $args
    [ "$status" -eq 1 ]
    [[ "$output" == *"is not installed"*"npx nightshift-agents@$PLUGIN_VERSION"*"$PKG/README.md"* ]] || false
  done
  [ ! -e "$STORE/$VERSION" ]
}

@test "every other hook with no core installed ends quietly and downloads nothing" {
  publish "$VERSION" "$CORE"
  for hook in hardhat pulse session-start prompt-submit clock-out-gate session-end; do
    run "$PKG/runtime/ns" hook claude "$hook" </dev/null
    [ "$status" -eq 0 ]
    [ -z "$output" ] || { echo "$hook: $output"; return 1; }
  done
  [ ! -e "$STORE" ]
}

@test "a session that starts with no core says what to install, in the reply its host reads" {
  publish "$VERSION" "$CORE"
  while read -r host words; do
    run "$PKG/runtime/ns" hook "$host" core-check </dev/null
    [ "$status" -eq 0 ]
    [[ "$(printf '%s' "$output" | jq -er "$words")" == *"npx nightshift-agents@$PLUGIN_VERSION"* ]] || { echo "$host: $output"; return 1; }
  done <<'HOSTS'
claude .systemMessage
codex .systemMessage
cursor .additional_context
antigravity .injectSteps[0].systemMessage.systemMessage
HOSTS
  [ ! -e "$STORE" ]
}

@test "a session that starts with its core installed is told nothing" {
  publish "$VERSION" "$CORE"
  "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION" >/dev/null
  for host in claude codex cursor antigravity; do
    run "$PKG/runtime/ns" hook "$host" core-check </dev/null
    [ "$status" -eq 0 ]
    [ -z "$output" ] || { echo "$host: $output"; return 1; }
  done
}

@test "any other verb with no core says where to install it, and downloads nothing" {
  publish "$VERSION" "$CORE"
  run "$PKG/runtime/ns" version
  [ "$status" -eq 1 ]
  [[ "$output" == *"not installed"*"$PKG/README.md"* ]] || false
  [ ! -e "$STORE" ]
}

@test "a core that a sandbox hides is said to be there, not missing" {
  [ "$(id -u)" -ne 0 ] || skip "root reads every folder"
  publish "$VERSION" "$CORE"
  "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION" >/dev/null
  chmod 000 "$STORE"
  run "$PKG/runtime/ns" status
  chmod 755 "$STORE"
  [ "$status" -eq 1 ]
  [[ "$output" == *"cannot be read at $STORE/$VERSION/$PLATFORM/ns"* ]] || false
  [[ "$output" == *"outside the sandbox"* ]] || false
  [[ "$output" != *"install it"* ]] || false
}

@test "a core that does not match its pinned digest is never run or installed" {
  publish "$VERSION" "$CORE"
  printf 'tampered' >>"$T/mirror/v$VERSION/ns-$PLATFORM"
  run "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION"
  [ "$status" -eq 1 ]
  [[ "$output" == *"does not match the SHA-256 pinned"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "a missing file leaves the working version untouched" {
  publish "$VERSION" "$CORE"
  "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION" >/dev/null
  publish 9.9.9 "$(stand_in 9.9.9)"
  rm "$T/mirror/v9.9.9/ns-$PLATFORM"
  run "$PKG/runtime/install-core" --from "$T/mirror/v9.9.9"
  [ "$status" -eq 1 ]
  [[ "$output" == *"no core asset at"* ]] || false
  [ ! -e "$STORE/9.9.9" ]
  [ "$("$STORE/$VERSION/$PLATFORM/ns" version)" = "$VERSION" ]
}

@test "an update installs beside the version a running shift still uses" {
  publish "$VERSION" "$CORE"
  "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION" >/dev/null
  publish 9.9.9 "$(stand_in 9.9.9)"
  run "$PKG/runtime/install-core" --from "$T/mirror/v9.9.9"
  [ "$status" -eq 0 ]
  [ "$("$PKG/runtime/ns" version)" = 9.9.9 ]
  [ "$("$STORE/$VERSION/$PLATFORM/ns" version)" = "$VERSION" ]
}

@test "a core that reports another version is refused" {
  publish "$VERSION" "$(stand_in 1.0.0-other)"
  run "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION"
  [ "$status" -eq 1 ]
  [[ "$output" == *"did not report version $VERSION"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
}

@test "a core the system cannot run is refused with the reason" {
  printf 'not a program for this platform\n' >"$T/foreign"
  publish "$VERSION" "$T/foreign"
  run "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION"
  [ "$status" -eq 1 ]
  [[ "$output" == *"refused to run the core"*"XDG_DATA_HOME"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
}

@test "--from installs the same verified asset from the file or its folder" {
  publish "$VERSION" "$CORE"
  mv "$T/mirror/v$VERSION" "$T/bundle"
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
  "$PKG/runtime/install-core" --from "$T/mirror/v$VERSION" >/dev/null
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

@test "an Intel program translated on Apple silicon is given the core the agents' hooks look for" {
  mkdir -p "$T/fakebin"
  printf '#!/bin/sh\ncase "$1" in -s) echo Darwin ;; *) echo x86_64 ;; esac\n' >"$T/fakebin/uname"
  printf '#!/bin/sh\necho 1\n' >"$T/fakebin/sysctl"
  chmod 755 "$T/fakebin/uname" "$T/fakebin/sysctl"
  PATH="$T/fakebin:$PATH" run "$PKG/runtime/ns" install-core --platform
  [ "$status" -eq 0 ]
  [ "$output" = darwin-arm64 ]
  printf '#!/bin/sh\nexit 1\n' >"$T/fakebin/sysctl"
  PATH="$T/fakebin:$PATH" run "$PKG/runtime/ns" install-core --platform
  [ "$output" = darwin-x64 ]
}

@test "a release that publishes no core for this platform says so" {
  publish "$VERSION" "$CORE"
  sed -i.bak '/^asset/d' "$PKG/runtime/core-release.tsv"
  run "$PKG/runtime/install-core"
  [ "$status" -eq 1 ]
  [[ "$output" == *"release $VERSION publishes no core for $PLATFORM"* ]] || false
}
