#!/usr/bin/env bats
# ns hosts: fake CLIs produce the table. A missing CLI reads not installed.
# A CLI with no model list, and an empty list, read the default only.

load helpers

LIB="$BATS_TEST_DIRNAME/../plugins/nightshift/lib/lib.sh"
HOSTS="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/hosts.sh"
NS="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/ns"
NSPS="$BATS_TEST_DIRNAME/../plugins/nightshift/runtime/windows/ns.ps1"

install_fakes() {
  local bin="$1"
  mkdir -p "$bin"
  cat >"$bin/cli" <<'EOF'
#!/bin/sh
name=$(basename "$0")
case "$name" in
  claude)
    case "${1:-}" in
      --version) printf '%s\n' '2.1.0 (Claude Code)'; exit 0 ;;
      auth)
        [ "${2:-}" = status ] || exit 0
        if [ "${NS_FAKE_AUTH:-}" = no ]; then
          printf '%s\n' '{"loggedIn": false}'
        else
          printf '%s\n' '{"loggedIn": true}'
        fi
        exit 0
        ;;
    esac
    ;;
  codex)
    case "${1:-}" in
      --version) printf '%s\n' 'codex-cli 0.172.0'; exit 0 ;;
      login)
        [ "${2:-}" = status ] || exit 0
        if [ "${NS_FAKE_AUTH:-}" = no ]; then
          printf '%s\n' 'Not logged in'
        else
          printf '%s\n' 'Logged in using ChatGPT'
        fi
        exit 0
        ;;
    esac
    ;;
  agent)
    case "${1:-}" in
      --version) printf '%s\n' '2026.12.04-3564be9'; exit 0 ;;
      status)
        if [ "${NS_FAKE_AUTH:-}" = no ]; then
          printf '%s\n' 'Not logged in'
        else
          printf '%s\n' 'Logged in as someone'
        fi
        exit 0
        ;;
      --list-models)
        if [ "${NS_FAKE_MODELS:-}" = empty ]; then exit 0; fi
        printf '%s\n' 'Available models' '' 'auto - Auto (default)' 'gpt-5.3-codex - Codex 5.3'
        exit 0
        ;;
    esac
    ;;
  agy)
    case "${1:-}" in
      --version) printf '%s\n' '1.5.20'; exit 0 ;;
      models)
        printf '%s\n' 'Fetching available models...'
        printf 'gemini-4-hydrogen-high\tGemini 4 Hydrogen (High)\n'
        exit 0
        ;;
    esac
    ;;
esac
exit 0
EOF
  chmod +x "$bin/cli"
  local n
  for n in claude codex agent agy; do
    cp "$bin/cli" "$bin/$n"
    chmod +x "$bin/$n"
  done
}

# report <bin> [auth] [models]
report() {
  env PATH="$1:/usr/bin:/bin" NS_FAKE_AUTH="${2:-}" NS_FAKE_MODELS="${3:-}" \
    bash -c '. "$1"; ns_hosts_report' _ "$LIB"
}

table() {
  cat <<'EOF'
host antigravity
cli agy
installed yes
version 1.5.20
signed-in unknown
model gemini-4-hydrogen-high

host claude
cli claude
installed yes
version 2.1.0
signed-in yes
model default

host codex
cli codex
installed yes
version 0.172.0
signed-in yes
model default

host cursor
cli agent
installed yes
version 2026.12.04-3564be9
signed-in yes
model auto default
model gpt-5.3-codex
EOF
}

@test "fake CLIs produce the host table" {
  bin="$BATS_TEST_TMPDIR/bin"
  install_fakes "$bin"
  run report "$bin"
  [ "$status" -eq 0 ]
  [ "$output" = "$(table)" ]
  run env PATH="$bin:/usr/bin:/bin" "$HOSTS"
  [ "$status" -eq 0 ]
  [ "$output" = "$(table)" ]
}

@test "a missing CLI reads not installed" {
  bin="$BATS_TEST_TMPDIR/bin-missing"
  install_fakes "$bin"
  rm -f "$bin/agent"
  run report "$bin"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q 'host cursor'
  printf '%s\n' "$output" | grep -q 'installed not installed'
  printf '%s\n' "$output" | grep -q 'version 2.1.0'
  ! printf '%s\n' "$output" | grep -q '2026.12.04-3564be9' || false
}

@test "a CLI without a model list reads its default only" {
  bin="$BATS_TEST_TMPDIR/bin-default"
  install_fakes "$bin"
  run report "$bin" no empty
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -q 'signed-in no'
  printf '%s\n' "$output" | grep -q 'signed-in unknown'
  # Claude and Codex have no list. Cursor's list came back empty. Each is default only.
  [ "$(printf '%s\n' "$output" | grep -c '^model default$')" -eq 3 ]
  ! printf '%s\n' "$output" | grep -q '^model auto' || false
  printf '%s\n' "$output" | grep -q '^model gemini-4-hydrogen-high$'
}

@test "a named host prints only its own block" {
  bin="$BATS_TEST_TMPDIR/bin-one"
  install_fakes "$bin"
  run env PATH="$bin:/usr/bin:/bin" "$HOSTS" cursor
  [ "$status" -eq 0 ]
  [ "$output" = "$(table | awk '/^host cursor$/ { on = 1 } on')" ]
  run env PATH="$bin:/usr/bin:/bin" "$HOSTS" robot
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'unknown argument: robot'
}

@test "ns hosts does not announce a workspace, and an unknown argument is refused" {
  bin="$BATS_TEST_TMPDIR/bin-dispatch"
  install_fakes "$bin"
  p="$(new_project hosts-dispatch)"
  run env -u CLAUDE_PROJECT_DIR -u CLAUDECODE -u CLAUDE_PLUGIN_ROOT \
    -u CODEX_PROJECT_DIR -u CODEX_HOME -u CODEX_SANDBOX -u CODEX_THREAD_ID -u CODEX_SESSION_ID \
    -u CURSOR_PROJECT_DIR -u CURSOR_PLUGIN_ROOT -u CURSOR_TRACE_ID -u NIGHTSHIFT_WORKSPACE \
    PATH="$bin:/usr/bin:/bin" NIGHTSHIFT_HOST=claude "CLAUDE_PROJECT_DIR=$p" "$NS" hosts
  [ "$status" -eq 0 ]
  [ "$(printf '%s\n' "$output" | head -1)" = "host antigravity" ]
  ! printf '%s\n' "$output" | grep -q '^workspace ' || false
  run env PATH="$bin:/usr/bin:/bin" "$HOSTS" --nope
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'unknown argument'
  grep -q 'NS_READONLY_VERBS="help bind path status doctor hosts"' "$NS"
  grep -q "'hosts'" "$NSPS"
}
