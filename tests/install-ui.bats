#!/usr/bin/env bats
# The app's screens released on their own: the core downloads a release, runtime/install-ui puts
# each verified release in the per-user store, one folder per version, and the core serves the
# newest one built for its contract. Every case works on a copy of the plugin folder outside the
# checkout, with its own home folder, and downloads come from a local mirror.

load helpers

setup() {
  T="$BATS_TEST_TMPDIR"
  PKG="$T/pkg/nightshift"
  mkdir -p "$T/pkg" "$T/home" "$T/mirror"
  cp -R "$BATS_TEST_DIRNAME/../plugins/nightshift" "$PKG"
  # A copy that names no screens; a case that wants named screens adds its own.
  sed -i.bak -E '/^(version|contract|sha256)	/d' "$PKG/runtime/ui-release.tsv"
  rm -rf "$PKG/bin" "$PKG/ui"
  CORE="$(core_bin)"
  mkdir -p "$PKG/bin" "$T/mirror/tags"
  cp "$CORE" "$PKG/bin/ns"
  export HOME="$T/home"
  unset XDG_DATA_HOME
  export NIGHTSHIFT_UI_MIRROR="file://$T/mirror/app-v{version}"
  export NIGHTSHIFT_UPDATES_INDEX="file://$T/mirror/tags/{package}"
  STORE="$HOME/.local/share/nightshift/ui"
  OURS="$("$CORE" ui --list-screens | sed -n '1s/^Core .*, contract //p')"
  [ -n "$OURS" ]
}

sha() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# screens <version> [<contract>] — a folder of built screens of that version; its path.
screens() {
  local dir="$T/built/$1/nightshift-ui"
  mkdir -p "$dir/assets"
  printf '<!doctype html><title>screens %s</title>\n' "$1" >"$dir/index.html"
  printf 'console.log("%s");\n' "$1" >"$dir/assets/app.js"
  printf '{\n  "version": "%s",\n  "contract": "%s"\n}\n' "$1" "${2:-$OURS}" >"$dir/manifest.json"
  printf '%s' "$dir"
}

# pack <folder of screens> <archive> — the archive a release publishes, with its checksum beside it.
pack() {
  mkdir -p "$(dirname "$2")"
  COPYFILE_DISABLE=1 tar -czf "$2" -C "$(dirname "$1")" nightshift-ui
  printf '%s  %s\n' "$(sha "$2")" "$(basename "$2")" >"$2.sha256"
}

# publish <version> [<contract>] — that release in the mirror; when it is built for this core, the
# registry's tag for this core's contract names it.
publish() {
  pack "$(screens "$@")" "$T/mirror/app-v$1/nightshift-ui-$1.tar.gz"
  [ -n "${2:-}" ] || printf '{"latest":"%s","contract-%s":"%s"}\n' "$1" "${OURS:0:16}" "$1" >"$T/mirror/tags/nightshift-ui"
}

# The store's whole content, to compare before and after a refused install.
store_listing() { (cd "$STORE" 2>/dev/null && find . | sort); }

@test "ns install-ui --version fetches that release into the store, and nothing is left behind" {
  publish 1.0.0
  run "$PKG/runtime/ns" install-ui --version 1.0.0
  [ "$status" -eq 0 ]
  [[ "$output" == "installed screens 1.0.0 at $STORE/1.0.0"* ]] || false
  cmp "$T/built/1.0.0/nightshift-ui/index.html" "$STORE/1.0.0/index.html"
  cmp "$T/built/1.0.0/nightshift-ui/assets/app.js" "$STORE/1.0.0/assets/app.js"
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "an installed version is kept as it is" {
  publish 1.0.0
  "$PKG/runtime/ns" install-ui --version 1.0.0 >/dev/null
  before="$(ls -li "$STORE/1.0.0/index.html")"
  rm -rf "$T/mirror"
  run "$PKG/runtime/ns" install-ui --version 1.0.0
  [ "$status" -eq 0 ]
  [[ "$output" == "screens 1.0.0 are installed at $STORE/1.0.0" ]] || false
  [ "$(ls -li "$STORE/1.0.0/index.html")" = "$before" ]
}

@test "with no version, the newest release published for this core's contract is installed" {
  publish 0.9.0
  publish 0.10.0
  publish 0.11.0 another-contract
  run "$PKG/runtime/ns" install-ui
  [ "$status" -eq 0 ]
  [[ "$output" == "installed screens 0.10.0 at $STORE/0.10.0"* ]] || false
  [ ! -e "$STORE/0.9.0" ] && [ ! -e "$STORE/0.11.0" ]
  run "$PKG/runtime/ns" install-ui
  [ "$status" -eq 0 ]
  [[ "$output" == "screens 0.10.0 are installed at $STORE/0.10.0" ]] || false
}

@test "the plugin's installer downloads nothing, and with no core a download says where to install it" {
  publish 1.0.0
  run "$PKG/runtime/install-ui" --version 1.0.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"downloads nothing"*"install-ui [--version <version>]"* ]] || false
  rm -rf "$PKG/bin"
  run "$PKG/runtime/ns" install-ui --version 1.0.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"not installed"*"$PKG/README.md"* ]] || false
  [ ! -e "$STORE/1.0.0" ]
}

@test "--from installs with no network: the archive, the folder that holds it, or built screens" {
  pack "$(screens 1.0.0)" "$T/bundle/nightshift-ui-1.0.0.tar.gz"
  pack "$(screens 1.1.0)" "$T/bundle/nightshift-ui-1.1.0.tar.gz"
  export NIGHTSHIFT_UI_MIRROR="file://$T/nowhere" NIGHTSHIFT_UPDATES_INDEX="file://$T/nowhere"
  run "$PKG/runtime/install-ui" --from "$T/bundle/nightshift-ui-1.0.0.tar.gz"
  [ "$status" -eq 0 ]
  [[ "$output" == "installed screens 1.0.0 at $STORE/1.0.0"* ]] || false
  [[ "$output" != *"not checked"* ]] || false
  run "$PKG/runtime/install-ui" --from "$T/bundle"
  [ "$status" -eq 0 ]
  [[ "$output" == "installed screens 1.1.0 at $STORE/1.1.0"* ]] || false
  run "$PKG/runtime/install-ui" --from "$(screens 1.2.0)"
  [ "$status" -eq 0 ]
  cmp "$T/built/1.2.0/nightshift-ui/manifest.json" "$STORE/1.2.0/manifest.json"
  [ -d "$STORE/1.0.0" ] && [ -d "$STORE/1.1.0" ]
}

@test "--from says so when the archive has no checksum beside it, and refuses one that differs" {
  pack "$(screens 1.0.0)" "$T/bundle/nightshift-ui-1.0.0.tar.gz"
  printf '%064d\n' 0 >"$T/bundle/nightshift-ui-1.0.0.tar.gz.sha256"
  run "$PKG/runtime/install-ui" --from "$T/bundle/nightshift-ui-1.0.0.tar.gz"
  [ "$status" -eq 1 ]
  [[ "$output" == *"does not match its published SHA-256"* ]] || false
  [ ! -e "$STORE/1.0.0" ]
  rm "$T/bundle/nightshift-ui-1.0.0.tar.gz.sha256"
  run "$PKG/runtime/install-ui" --from "$T/bundle/nightshift-ui-1.0.0.tar.gz"
  [ "$status" -eq 0 ]
  [[ "$output" == *"SHA-256 is not checked"*"installed screens 1.0.0"* ]] || false
}

@test "a download that misses its published digest is refused, and the store stays as it was" {
  publish 1.0.0
  "$PKG/runtime/ns" install-ui --version 1.0.0 >/dev/null
  publish 1.1.0
  printf 'tampered' >>"$T/mirror/app-v1.1.0/nightshift-ui-1.1.0.tar.gz"
  before="$(store_listing)"
  run "$PKG/runtime/ns" install-ui --version 1.1.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"does not match its published SHA-256"*"nothing was installed"* ]] || false
  [ "$(store_listing)" = "$before" ]
}

# name_screens <version> <sha256> — the plugin copy names that release of the screens.
name_screens() {
  printf 'version\t%s\ncontract\t%s\nsha256\t%s\n' "$1" "$OURS" "$2" >>"$PKG/runtime/ui-release.tsv"
}

@test "--named installs the screens the plugin copy names, checked against its own digest" {
  publish 1.0.0
  publish 2.0.0
  run "$PKG/runtime/ns" install-ui --named
  [ "$status" -eq 1 ]
  [[ "$output" == *"names no version"* ]] || false
  name_screens 1.0.0 "$(sha "$T/mirror/app-v1.0.0/nightshift-ui-1.0.0.tar.gz")"
  # The plugin's digest is the one that counts, so the file beside the archive is not asked for.
  rm "$T/mirror/app-v1.0.0/nightshift-ui-1.0.0.tar.gz.sha256"
  run "$PKG/runtime/ns" install-ui --named
  [ "$status" -eq 0 ]
  [ -f "$STORE/1.0.0/index.html" ]
  [ ! -e "$STORE/2.0.0" ]
}

@test "--named refuses an archive other than the one the plugin copy names" {
  publish 1.0.0
  name_screens 1.0.0 "$(printf 'another' | sha /dev/stdin)"
  run "$PKG/runtime/ns" install-ui --named
  [ "$status" -eq 1 ]
  [[ "$output" == *"does not match"* ]] || false
  [ ! -e "$STORE/1.0.0" ]
}

@test "a download that fails leaves the store as it was and names the offline way" {
  publish 1.0.0
  "$PKG/runtime/ns" install-ui --version 1.0.0 >/dev/null
  before="$(store_listing)"
  run "$PKG/runtime/ns" install-ui --version 7.7.7
  [ "$status" -eq 1 ]
  [[ "$output" == *"could not download"*"--from"* ]] || false
  [ "$(store_listing)" = "$before" ]
  publish 1.1.0
  rm "$T/mirror/app-v1.1.0/nightshift-ui-1.1.0.tar.gz.sha256"
  run "$PKG/runtime/ns" install-ui --version 1.1.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"could not download"*".sha256"* ]] || false
  [ "$(store_listing)" = "$before" ]
}

@test "screens whose manifest names another version are refused" {
  pack "$(screens 1.0.0)" "$T/mirror/app-v2.0.0/nightshift-ui-2.0.0.tar.gz"
  run "$PKG/runtime/ns" install-ui --version 2.0.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"names version 1.0.0, not 2.0.0"* ]] || false
  [ ! -e "$STORE/2.0.0" ] && [ ! -e "$STORE/1.0.0" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "screens with no manifest, or one that names no version and contract, are refused" {
  dir="$(screens 1.0.0)"
  rm "$dir/manifest.json"
  pack "$dir" "$T/mirror/app-v1.0.0/nightshift-ui-1.0.0.tar.gz"
  run "$PKG/runtime/ns" install-ui --version 1.0.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"hold no manifest.json"* ]] || false
  printf '{ "version": "1.0.0" ' >"$dir/manifest.json"
  run "$PKG/runtime/install-ui" --from "$dir"
  [ "$status" -eq 1 ]
  [[ "$output" == *"names no version and contract"* ]] || false
  [ ! -e "$STORE/1.0.0" ]
}

@test "an archive with an entry outside its folder, or a link, is refused before it is unpacked" {
  command -v python3 >/dev/null || skip "python3 writes the hostile archives"
  dir="$(screens 1.0.0)"
  mkdir -p "$T/mirror/app-v1.0.0" "$T/mirror/app-v1.0.1" "$T/mirror/app-v1.0.2"
  python3 - "$dir" "$T/mirror/app-v1.0.0/nightshift-ui-1.0.0.tar.gz" "$T/mirror/app-v1.0.1/nightshift-ui-1.0.1.tar.gz" \
    "$T/mirror/app-v1.0.2/nightshift-ui-1.0.2.tar.gz" <<'PY'
import io, sys, tarfile
screens, escaping, linked, hard_linked = sys.argv[1:]
with tarfile.open(escaping, "w:gz") as tar:
    tar.add(screens, "nightshift-ui")
    entry = tarfile.TarInfo("nightshift-ui/../../../escaped")
    entry.size = 4
    tar.addfile(entry, io.BytesIO(b"out\n"))
with tarfile.open(linked, "w:gz") as tar:
    tar.add(screens, "nightshift-ui")
    entry = tarfile.TarInfo("nightshift-ui/assets/link")
    entry.type = tarfile.SYMTYPE
    entry.linkname = "/etc"
    tar.addfile(entry)
with tarfile.open(hard_linked, "w:gz") as tar:
    tar.add(screens, "nightshift-ui")
    entry = tarfile.TarInfo("nightshift-ui/assets/second-name")
    entry.type = tarfile.LNKTYPE
    entry.linkname = "nightshift-ui/index.html"
    tar.addfile(entry)
PY
  for v in 1.0.0 1.0.1 1.0.2; do
    a="$T/mirror/app-v$v/nightshift-ui-$v.tar.gz"
    printf '%s\n' "$(sha "$a")" >"$a.sha256"
  done
  run "$PKG/runtime/ns" install-ui --version 1.0.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"outside its nightshift-ui/ folder"* ]] || false
  run "$PKG/runtime/ns" install-ui --version 1.0.1
  [ "$status" -eq 1 ]
  [[ "$output" == *"links or special files"* ]] || false
  run "$PKG/runtime/ns" install-ui --version 1.0.2
  [ "$status" -eq 1 ]
  [[ "$output" == *"links or special files"* ]] || false
  [ -z "$(find "$T" -name escaped)" ]
  [ ! -e "$STORE/1.0.0" ] && [ ! -e "$STORE/1.0.1" ] && [ ! -e "$STORE/1.0.2" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
}

@test "a newer version installs beside the earlier one" {
  publish 1.0.0
  publish 1.1.0
  "$PKG/runtime/ns" install-ui --version 1.0.0 >/dev/null
  run "$PKG/runtime/ns" install-ui
  [ "$status" -eq 0 ]
  [ "$(cat "$STORE/1.0.0/index.html")" = "$(cat "$T/built/1.0.0/nightshift-ui/index.html")" ]
  [ "$(cat "$STORE/1.1.0/index.html")" = "$(cat "$T/built/1.1.0/nightshift-ui/index.html")" ]
}

@test "--list with no core lists the store; with one, the core says which screens it serves" {
  publish 0.9.0
  publish 0.10.0
  publish 0.11.0 another-contract
  for v in 0.9.0 0.10.0 0.11.0; do "$PKG/runtime/ns" install-ui --version "$v" >/dev/null; done
  rm -rf "$PKG/bin"
  run "$PKG/runtime/install-ui" --list
  [ "$status" -eq 0 ]
  for v in 0.9.0 0.10.0 0.11.0; do [[ "$output" == *"$v"*"$STORE/$v"* ]] || false; done
  [[ "$output" == *"0.11.0"*"contract another-contract"*"core this copy runs is not installed"*"$PKG/README.md"* ]] || false

  mkdir -p "$PKG/bin"
  cp "$CORE" "$PKG/bin/ns"
  run "$PKG/runtime/ns" install-ui --list
  [ "$status" -eq 0 ]
  [[ "$output" == *"Serving the app's screens 0.10.0 from $STORE/0.10.0"* ]] || false
  [[ "$output" == *"Screens 0.11.0 at $STORE/0.11.0 are skipped"*"another core"*"install-ui --version"* ]] || false
}

@test "--pin serves an earlier version until --unpin, and only an installed one" {
  publish 0.9.0
  publish 0.10.0
  for v in 0.9.0 0.10.0; do "$PKG/runtime/ns" install-ui --version "$v" >/dev/null; done
  run "$PKG/runtime/install-ui" --pin 0.8.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"0.8.0 are not installed"* ]] || false
  run "$PKG/runtime/install-ui" --pin 0.9.0
  [ "$status" -eq 0 ]
  run "$PKG/runtime/install-ui" --list
  [[ "$output" == *"Serving the app's screens 0.9.0 from $STORE/0.9.0 (the per-user store, pinned)"* ]] || false
  run "$PKG/runtime/install-ui" --unpin
  [ "$status" -eq 0 ]
  run "$PKG/runtime/install-ui" --list
  [[ "$output" == *"Serving the app's screens 0.10.0 from"* ]] || false
}

@test "--remove deletes one version, so the core falls back to the one before" {
  publish 0.9.0
  publish 0.10.0
  for v in 0.9.0 0.10.0; do "$PKG/runtime/ns" install-ui --version "$v" >/dev/null; done
  "$PKG/runtime/install-ui" --pin 0.10.0 >/dev/null
  run "$PKG/runtime/install-ui" --remove 0.10.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"pinned"*"--unpin"* ]] || false
  [ -f "$STORE/0.10.0/index.html" ]
  "$PKG/runtime/install-ui" --unpin >/dev/null
  run "$PKG/runtime/install-ui" --remove 0.10.0
  [ "$status" -eq 0 ]
  [ ! -e "$STORE/0.10.0" ]
  [ -f "$STORE/0.9.0/index.html" ]
  [ -z "$(ls -A "$STORE/.incoming")" ]
  run "$PKG/runtime/install-ui" --list
  [[ "$output" == *"Serving the app's screens 0.9.0 from"* ]] || false
  run "$PKG/runtime/install-ui" --remove 0.10.0
  [ "$status" -eq 1 ]
  [[ "$output" == *"0.10.0 are not installed"* ]] || false
}

@test "a version that is not one, and options that do not go together, are refused" {
  run "$PKG/runtime/ns" install-ui --version ../../elsewhere
  [ "$status" -eq 1 ]
  [[ "$output" == *"is not a version"* ]] || false
  run "$PKG/runtime/install-ui" --from "$T" --version ../../elsewhere
  [ "$status" -eq 1 ]
  [[ "$output" == *"is not a version"* ]] || false
  run "$PKG/runtime/install-ui" --remove 1.0.0 --pin 1.0.0
  [ "$status" -eq 2 ]
  run "$PKG/runtime/install-ui" --list --version 1.0.0
  [ "$status" -eq 2 ]
  [ ! -e "$STORE" ]
}

@test "XDG_DATA_HOME moves the store" {
  publish 1.0.0
  export XDG_DATA_HOME="$T/data"
  run "$PKG/runtime/ns" install-ui --version 1.0.0
  [ "$status" -eq 0 ]
  [ -f "$T/data/nightshift/ui/1.0.0/index.html" ]
  [ ! -e "$STORE" ]
}

@test "the PowerShell installer installs, refuses, pins and removes the same way" {
  command -v pwsh >/dev/null || skip "pwsh is not installed"
  run pwsh -NoProfile -NonInteractive -File "$BATS_TEST_DIRNAME/windows/install-ui.ps1"
  [ "$status" -eq 0 ]
  [[ "$output" != *"not ok"* ]] || false
}
