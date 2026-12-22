#!/bin/sh
# The checks one clean container runs on a packaged release, with no network:
#
#   in-container.sh npm <core package>     install nightshift-agents with npm alone and start it
#   in-container.sh native                 unpack the native archive and start it
#   in-container.sh channels               one workspace through the native install and the npm app
#   in-container.sh versions <core>        the same, the native install running the core at <core>
#
# /release holds the packaging tool's output and /tests this folder. `npm` and `channels` need
# Node and npm, `channels` git too, `native` nothing but a shell and tar.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
release=/release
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

# wait_for <file> <pattern> — until <file> holds a line matching <pattern>, at most 60 s.
wait_for() {
  tries=0
  until grep -q "$2" "$1" 2>/dev/null; do
    tries=$((tries + 1))
    [ "$tries" -lt 600 ] || fail "no line matching $2 in $1 after 60 s" "$(cat "$1" 2>/dev/null)"
    sleep 0.1
  done
}

# page_status <url> — the HTTP status of a GET, by whichever of node, wget or bash is installed.
page_status() {
  if command -v node >/dev/null 2>&1; then
    node -e 'fetch(process.argv[1]).then((r) => console.log(r.status))' "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -S -O /dev/null "$1" 2>&1 | awk '/^ *HTTP\//{code=$2} END{print code}'
  else
    bash -c 'u=${1#http://}; exec 3<>"/dev/tcp/${u%%:*}/${u##*:}"; printf "GET / HTTP/1.0\r\nHost: %s\r\n\r\n" "$u" >&3; head -n1 <&3 | cut -d" " -f2' _ "$1"
  fi
}

# start_app <log> <command…> — the app started in the background; its address is in $url once it
# printed its start lines.
start_app() {
  log="$1"
  shift
  "$@" --no-open --port 0 >"$log" 2>&1 &
  app_pid=$!
  wait_for "$log" '^Core '
  url="$(sed -n 's/^Nightshift is running at //p' "$log")"
}

stop_app() {
  kill "$app_pid"
  wait "$app_pid" 2>/dev/null || true
}

# registry [folder] — a registry of the packages in the folder, the release's by default; its
# address is in $REGISTRY.
registry() {
  : >/tmp/registry.log
  node "$here/registry.mjs" "${1:-$release/npm}" 0 >/tmp/registry.log 2>&1 &
  wait_for /tmp/registry.log '^registry '
  REGISTRY="$(sed -n 's/^registry //p' /tmp/registry.log)"
}

# older_release <folder> — the release's packages, and beside them an app and screens of version
# 0.0.1 made for another core, linked by a dist-tag as releases up to 0.62.0 are.
older_release() {
  cp -R "$release/npm" "$1"
  mkdir -p /tmp/older/ui /tmp/older/agents
  printf '{"name":"nightshift-ui","version":"0.0.1"}\n' >/tmp/older/ui/package.json
  printf '{"name":"nightshift-agents","version":"0.0.1","dependencies":{"nightshift-ui":"contract-older"}}\n' >/tmp/older/agents/package.json
  for package in ui agents; do (cd "/tmp/older/$package" && npm pack --silent --pack-destination "$1" >/dev/null); done
  node -e 'const fs = require("fs"); const tags = JSON.parse(fs.readFileSync(process.argv[1], "utf8")); tags["nightshift-ui"]["contract-older"] = "0.0.1"; fs.writeFileSync(process.argv[1], JSON.stringify(tags));' "$1/dist-tags.json"
}

# screens_of <folder> — the version of the screens npm installed there.
screens_of() {
  node -p 'require(process.argv[1] + "/node_modules/nightshift-ui/package.json").version' "$1"
}

# install_app <folder> [npm flags…] — nightshift-agents installed in <folder> from the registry.
install_app() {
  mkdir -p "$1"
  (cd "$1" && shift && npm init -y >/dev/null && npm install --no-audit --no-fund --registry "$REGISTRY" "$@" nightshift-agents >/tmp/npm-install.log 2>&1) ||
    fail "npm install nightshift-agents failed" "$(cat /tmp/npm-install.log)"
}

unpack_native() {
  mkdir -p /opt/native
  for archive in "$release"/native/*.tar.gz; do tar -xzf "$archive" -C /opt/native; done
  [ -x /opt/native/nightshift/runtime/ns ] || fail "the native archive holds no nightshift/runtime/ns"
}

# core_packages <node_modules> — the platform core packages npm installed there.
core_packages() {
  for package in "$1"/nightshift-core-*; do
    [ ! -d "$package" ] || basename "$package"
  done
}

# The core's version, from the name of a platform package.
version=""
for package in "$release"/npm/nightshift-core-*.tgz; do
  version="${package##*-}"
  version="${version%.tgz}"
done
[ -n "$version" ] || fail "no core package in $release/npm"

case "${1:-}" in
  npm)
    core_package="nightshift-core-$2"
    registry
    install_app /app
    cores="$(core_packages /app/node_modules)"
    [ "$cores" = "$core_package" ] || fail "npm installed the core packages [$cores], not only $core_package"
    ok "npm installs only $core_package beside the app and its screens"
    scripts="$(node -e 'for (const p of process.argv.slice(1)) { const s = require(p + "/package.json").scripts ?? {}; const run = ["preinstall", "install", "postinstall", "prepare"].filter((name) => name in s); if (run.length) console.log(p, run); }' /app/node_modules/nightshift-agents /app/node_modules/nightshift-ui "/app/node_modules/$core_package")"
    [ -z "$scripts" ] || fail "a package runs scripts at install" "$scripts"
    ok "no package runs a script at install"

    start_app /tmp/app.log /app/node_modules/.bin/nightshift-agents
    store="$HOME/.local/share/nightshift/core/$version"
    grep -q "^Core $version at $store/" /tmp/app.log || fail "the app does not run core $version from $store" "$(cat /tmp/app.log)"
    cmp "/app/node_modules/$core_package/bin/ns" "$store"/*/ns || fail "the stored core differs from the package's"
    ok "the app runs the package's core $version from the per-user store"
    ! grep -q 'screens are not installed' /tmp/app.log || fail "the app found no screens" "$(cat /tmp/app.log)"
    [ "$(page_status "$url")" = 200 ] || fail "the app's page did not answer 200"
    ok "the app serves its screens from the UI package"
    stop_app

    new="$(screens_of /app)"
    older_release /tmp/older-npm
    registry /tmp/older-npm
    mkdir -p /updated
    (cd /updated && npm init -y && npm install --no-audit --no-fund --registry "$REGISTRY" nightshift-agents@0.0.1) >/tmp/npm-older.log 2>&1 ||
      fail "the older app did not install" "$(cat /tmp/npm-older.log)"
    [ "$(screens_of /updated)" = 0.0.1 ] || fail "the older app did not install its own screens"
    (cd /updated && npm install --no-audit --no-fund --registry "$REGISTRY" nightshift-agents@latest) >/tmp/npm-update.log 2>&1 ||
      fail "the update failed" "$(cat /tmp/npm-update.log)"
    [ "$(screens_of /updated)" = "$new" ] || fail "the update left screens $(screens_of /updated), not $new"
    start_app /tmp/updated.log /updated/node_modules/.bin/nightshift-agents
    ! grep -q 'built for another core' /tmp/updated.log || fail "the updated app runs screens of another core" "$(cat /tmp/updated.log)"
    stop_app
    ok "an update in place brings the screens that fit the new core"

    install_app /without --omit=optional
    [ -z "$(core_packages /without/node_modules)" ] || fail "--omit=optional still installed a core"
    start_app /tmp/kept.log /without/node_modules/.bin/nightshift-agents
    stop_app
    ok "without the platform package, the app still starts on the core already in the store"
    if (cd /without && HOME=/tmp/empty-home npx nightshift-agents --no-open --port 0 >/tmp/missing.log 2>&1); then
      fail "the app started with no core anywhere" "$(cat /tmp/missing.log)"
    fi
    if ! grep -q "npm did not install $core_package" /tmp/missing.log || ! grep -q -- '--include=optional' /tmp/missing.log; then
      fail "the missing platform package is not explained with its remedy" "$(cat /tmp/missing.log)"
    fi
    ok "with no core anywhere, the app names the missing package and the reinstall command"
    if (cd /without && HOME=/tmp/empty-home NODE_OPTIONS="--import=$here/unknown-platform.mjs" npx nightshift-agents --no-open >/tmp/unknown.log 2>&1); then
      fail "the app started on a platform no core is published for" "$(cat /tmp/unknown.log)"
    fi
    grep -q 'no Nightshift core is published for' /tmp/unknown.log || fail "an unsupported platform is not explained" "$(cat /tmp/unknown.log)"
    ok "on a platform with no published core (simulated), the app says so and names the checkout route"
    ;;
  native)
    unpack_native
    ns=/opt/native/nightshift/runtime/ns
    [ "$("$ns" version)" = "$version" ] || fail "the native install reports $("$ns" version), not $version"
    ok "the native install runs core $version with nothing else installed"
    mkdir -p /work/site
    "$ns" scaffold --project /work/site >/tmp/scaffold.log 2>&1 || fail "the native install cannot set up a project" "$(cat /tmp/scaffold.log)"
    [ -f /work/site/.nightshift/state-version ] || fail "setup wrote no state"
    ok "the native install sets up a project"
    start_app /tmp/app.log "$ns" ui
    grep -q "^Core $version at /opt/native/nightshift/bin/ns" /tmp/app.log || fail "the app does not run the archive's own core" "$(cat /tmp/app.log)"
    ! grep -q 'screens are not installed' /tmp/app.log || fail "the archive's screens were not found" "$(cat /tmp/app.log)"
    [ "$(page_status "$url")" = 200 ] || fail "the app's page did not answer 200"
    ok "the native install serves the app from its own core and screens"
    stop_app
    ;;
  channels | versions)
    unpack_native
    if [ "$1" = versions ]; then
      cp "$2" /opt/native/nightshift/bin/ns
      other="$(/opt/native/nightshift/bin/ns version)"
      [ "$other" != "$version" ] || fail "the second core reports the release's own version $version"
      ok "the native install runs core $other beside the app's $version"
    fi
    registry
    install_app /app
    node "$here/cross-channel.mjs" --plugin-ns /opt/native/nightshift/runtime/ns --app /app/node_modules/.bin/nightshift-agents
    ;;
  *)
    printf 'usage: in-container.sh npm <core package> | native | channels | versions <core>\n' >&2
    exit 2
    ;;
esac
[ "$checks" -eq 0 ] || printf 'packed-install %s: %s checks passed\n' "$1" "$checks"
