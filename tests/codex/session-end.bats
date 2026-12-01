load ../helpers

HOOKS="$BATS_TEST_DIRNAME/../../plugins/nightshift/hooks"
CODEX_HOOKS="$HOOKS/codex"

codex_session_end() {
  local p="$1" sid="$2" reason="${3:-other}"
  hook_payload "$(jq -nc --arg p "$p" --arg sid "$sid" --arg reason "$reason" \
    '{session_id:$sid,cwd:$p,reason:$reason}')" \
    env CODEX_PROJECT_DIR="$p" bash "$CODEX_HOOKS/../run.sh" codex session-end
}

@test "codex session-end writes the marker only for the bound session" {
  p="$(new_project)"
  punch_open "$p"
  printf 'right-id\n\n\n\ncodex\n' >"$p/.nightshift/.shift-session"
  codex_session_end "$p" wrong-id other
  [ ! -f "$p/.nightshift/.session-end" ]
  codex_session_end "$p" right-id other
  grep -q 'clean session end (other)' "$p/.nightshift/.session-end"
}

@test "codex session-end is a no-op for a watchman revival" {
  p="$(new_project)"
  punch_open "$p"
  printf 'right-id\n\n\n\ncodex\n' >"$p/.nightshift/.shift-session"
  jq -nc --arg p "$p" '{session_id:"right-id",cwd:$p,reason:"other"}' |
    env CODEX_PROJECT_DIR="$p" NIGHTSHIFT_REVIVAL=1 bash "$CODEX_HOOKS/../run.sh" codex session-end
  [ ! -f "$p/.nightshift/.session-end" ]
}

@test "codex session-end writes the marker only for the process holding the lease" {
  p="$(new_project)"
  punch_open "$p"
  printf 'right-id\n\n\n\ncodex\n' >"$p/.nightshift/.shift-session"
  printf 'right-id\ncodex\n2\nrevival-nonce\n999999\nMon Jan  1 00:00:00 2026\n' \
    >"$p/.nightshift/.shift-lease"
  codex_session_end "$p" right-id other
  [ ! -f "$p/.nightshift/.session-end" ]
  jq -nc --arg p "$p" '{session_id:"right-id",cwd:$p,reason:"other"}' |
    env CODEX_PROJECT_DIR="$p" NIGHTSHIFT_LEASE_NONCE=revival-nonce \
      NIGHTSHIFT_LEASE_GENERATION=2 bash "$CODEX_HOOKS/../run.sh" codex session-end
  grep -q 'clean session end (other)' "$p/.nightshift/.session-end"
}

@test "codex session-end records reason other even without a payload reason" {
  p="$(new_project)"
  punch_open "$p"
  printf 'right-id\n\n\n\ncodex\n' >"$p/.nightshift/.shift-session"
  jq -nc --arg p "$p" '{session_id:"right-id",cwd:$p}' |
    env CODEX_PROJECT_DIR="$p" bash "$CODEX_HOOKS/../run.sh" codex session-end
  grep -q 'clean session end (other)' "$p/.nightshift/.session-end"
}
