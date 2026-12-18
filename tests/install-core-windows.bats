#!/usr/bin/env bats
# The same installation through the PowerShell launcher and installer the Windows hooks call, run by
# pwsh. The scripts read the platform at run time, so on macOS and Linux they install that
# platform's core; every case works on a copy of the plugin folder outside the checkout.

load helpers

setup() {
  command -v pwsh >/dev/null || skip "pwsh is not installed"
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

ps() { pwsh -NoProfile -NonInteractive -File "$PKG/runtime/windows/$1" "${@:2}"; }

@test "install-core.ps1 fetches the pinned core, and ns.ps1 runs it" {
  publish "$VERSION" "$CORE"
  run ps install-core.ps1
  [ "$status" -eq 0 ]
  [[ "$output" == "installed core $VERSION for $PLATFORM at $STORE/$VERSION/$PLATFORM/ns" ]] || false
  run ps ns.ps1 version
  [ "$status" -eq 0 ]
  [ "$output" = "$VERSION" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "ns.ps1 runs a hook with no core by naming the repair, and downloads nothing" {
  publish "$VERSION" "$CORE"
  run ps ns.ps1 hook claude hardhat </dev/null
  [ "$status" -eq 1 ]
  [[ "$output" == *"not installed"*"ns.ps1\" install-core"* ]] || false
  [ ! -e "$STORE" ]
}

@test "ns.ps1 installs the missing core for any other verb, then runs it" {
  publish "$VERSION" "$CORE"
  run ps ns.ps1 version
  [ "$status" -eq 0 ]
  [ "${lines[${#lines[@]}-1]}" = "$VERSION" ]
}

@test "install-core.ps1 never runs or installs a core that misses its pinned digest" {
  publish "$VERSION" "$CORE"
  printf 'tampered' >>"$T/mirror/v$VERSION/ns-$PLATFORM"
  run ps install-core.ps1
  [ "$status" -eq 1 ]
  [[ "$output" == *"does not match the SHA-256 pinned"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "install-core.ps1 refuses a core that reports another version, and keeps the working one" {
  publish "$VERSION" "$CORE"
  ps install-core.ps1 >/dev/null
  publish 9.9.9 "$(stand_in 1.0.0-other)"
  run ps install-core.ps1
  [ "$status" -eq 1 ]
  [[ "$output" == *"did not report version 9.9.9"* ]] || false
  [ ! -e "$STORE/9.9.9" ]
  [ "$("$STORE/$VERSION/$PLATFORM/ns" version)" = "$VERSION" ]
}

@test "install-core.ps1 refuses a core the system cannot run" {
  printf 'not a program for this platform\n' >"$T/foreign"
  publish "$VERSION" "$T/foreign"
  run ps install-core.ps1
  [ "$status" -eq 1 ]
  [[ "$output" == *"refused to run the core"* ]] || false
  [ ! -e "$STORE/$VERSION" ]
}

@test "ns.ps1 install-core installs from a folder with no network" {
  publish "$VERSION" "$CORE"
  mv "$T/mirror/v$VERSION" "$T/bundle"
  run ps ns.ps1 install-core --from "$T/bundle"
  [ "$status" -eq 0 ]
  cmp "$CORE" "$STORE/$VERSION/$PLATFORM/ns"
}
