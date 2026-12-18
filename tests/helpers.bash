# Shared helpers for the Bats suites.
# Paths are relative to this file so suites in subfolders resolve the plugin too.
_TEST_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RULES_TEMPLATE="$_TEST_ROOT/../plugins/nightshift/config/nightshift-rules-template.json"

# The suite must see only the env a test passes explicitly: a developer's own shell (or a host
# that feeds settings env into commands) must never leak NIGHTSHIFT_* into fixtures.
while IFS='=' read -r _v _; do
  case "$_v" in NIGHTSHIFT_*) unset "$_v" ;; esac
done < <(env)

# new_project [name] — an isolated armed project with its own git repo and a .nightshift dir.
# Echoes the path.
new_project() {
  local p="$BATS_TEST_TMPDIR/${1:-proj}"
  mkdir -p "$p/.nightshift" || return
  cp "$RULES_TEMPLATE" "$p/.nightshift/rules.json" || return
  : >"$p/.nightshift/.shift-armed" || return
  git -C "$p" init -q || return
  git -C "$p" config user.email dev@example.com || return
  git -C "$p" config user.name tester || return
  # A developer's global signing config must not reach fixture commits made on a narrowed PATH.
  git -C "$p" config commit.gpgsign false || return
  git -C "$p" commit -q --allow-empty -m init || return
  printf '%s' "$p"
}

punch_open() { printf '## Items\n- [ ] **1. first.**\n- [x] **2. done.**\n' >"$1/.nightshift/punch-list.md"; }

# core_bin — the built Nightshift core the checkout's launcher finds. Fails, naming the build
# command, when the core has not been built.
core_bin() {
  local core="$_TEST_ROOT/../core/target" b
  for b in "$core/release/ns" "$core/debug/ns"; do
    [ -x "$b" ] && { printf '%s' "$b"; return 0; }
  done
  echo "no built core under $core: run cargo build --manifest-path core/Cargo.toml" >&2
  return 1
}

is_block() { printf '%s' "$1" | grep -q '"decision":"block"' && printf '%s' "$1" | jq -e . >/dev/null; }
is_deny() { printf '%s' "$1" | grep -q '"permissionDecision":"deny"' && printf '%s' "$1" | jq -e . >/dev/null; }
