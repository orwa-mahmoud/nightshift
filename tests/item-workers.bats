#!/usr/bin/env bats
# Worker, Review and Fallback lines: the item, then the contract, then workers.helper.fallback.
# A helper that exits at once on a usage limit is started again on the next entry.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
AWK="$PLUGIN/lib/item-workers.awk"
START_HELPER="$PLUGIN/runtime/start-helper.sh"
START_RUN="$PLUGIN/runtime/start-run.sh"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }

NS_TEST_W=""
NS_TEST_H=""

teardown() {
  if [ -n "$NS_TEST_W" ] && [ -n "$NS_TEST_H" ]; then
    stop_run_processes "$NS_TEST_W" "$NS_TEST_H" || :
  fi
  NS_TEST_W=""
  NS_TEST_H=""
  if [ -n "${FAKE_AGENT_PIDS:-}" ] && [ -f "$FAKE_AGENT_PIDS" ]; then
    while IFS= read -r pid; do
      case "$pid" in '' | *[!0-9]*) ;; *) kill "$pid" 2>/dev/null || : ;; esac
    done <"$FAKE_AGENT_PIDS"
  fi
}

start_run() { # <workspace> <plan>
  local w="$1" plan="$2"
  (cd "$w" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$w" \
    bash "$START_RUN" --project "$w" --plan "$plan" --host claude)
}

stop_run_processes() {
  local f pid rel base
  rel="$(lib ns_layout_run_dir "$1/.nightshift" "$2" 2>/dev/null)" || rel="runs/$2"
  base="$1/.nightshift/$rel"
  for f in "$base/run/.watchman" "$base/run/.shift-lease"; do
    [ -f "$f" ] || continue
    if [ "${f##*/}" = .watchman ]; then pid="$(sed -n 1p "$f")"; else pid="$(sed -n 5p "$f")"; fi
    case "$pid" in '' | *[!0-9]*) ;; *) pkill -P "$pid" 2>/dev/null || :; kill "$pid" 2>/dev/null || : ;; esac
  done
}

helper_home() { printf '%s/.nightshift/runs/export-csv/helpers/%s-%s' "$1" "$2" "$3"; }

helper_gone() {
  [ ! -e "$1/.nightshift/runs/export-csv-$2-$3" ]
  [ ! -e "$(helper_home "$1" "$2" "$3")" ]
}

helper_parent() {
  local w wt
  w="$(runs_site "$1")"
  start_run "$w" "Export CSV" >/dev/null || return 1
  sed -i.bak 's/<!-- id: [a-z0-9]* -->/<!-- id: ab12 -->/' "$w/.nightshift/runs/export-csv/punch-list.md"
  : >"$w/.nightshift/runs/export-csv/run/.shift-armed"
  wt="$(NIGHTSHIFT_RUN=export-csv lib ns_work_target "$w")"
  printf 'parent change\n' >"$wt/parent.txt"
  git -C "$wt" add parent.txt
  git -C "$wt" -c user.name=t -c user.email=t@example.com commit -q -m 'feat: parent'
  printf '%s' "$w"
}

install_fakes() {
  local bin="$1" name
  mkdir -p "$bin"
  cat >"$bin/host-fake" <<'STUB'
#!/usr/bin/env bash
name="$(basename "$0")"
case "$name" in
  agent) host=cursor ;;
  agy) host=antigravity ;;
  *) host="$name" ;;
esac
if [ "$name" = agent ] && [ "${1:-}" = create-chat ]; then
  printf '%s\n' chat-77
  exit 0
fi
printf '%s\n' "$host" >>"$FAKE_AGENT_CALLS"
printf '%s\n' "$$" >>"$FAKE_AGENT_PIDS"
if [ "$host" = "${NS_FAIL_HOST:-}" ]; then
  printf '%s\n' "${NS_FAIL_TEXT:-usage limit reached}" >&2
  exit 1
fi
sleep 30
STUB
  for name in claude codex agent agy; do
    cp "$bin/host-fake" "$bin/$name"
    chmod +x "$bin/$name"
  done
}

fallback_next() { # <workspace> <tried>
  NIGHTSHIFT_RUN=prec bash -c '. "$1"; ns_item_fallback_next "$2" ab12 "$3"' _ "$LIB" "$1" "$2"
}

@test "the skill, the helpers reference and the plan room name the same three lines" {
  grep -qF 'then the same line in the contract, then the rules file'"'"'s' \
    "$PLUGIN/skills/nightshift/references/shift/helpers.md"
  grep -qF 'Stuck means no commit and no receipt progress' \
    "$PLUGIN/skills/nightshift/references/shift/helpers.md"
  grep -qF 'Review: none' "$PLUGIN/skills/nightshift/references/shift/helpers.md"
  grep -qF 'follow that item'"'"'s fallback order' \
    "$PLUGIN/skills/nightshift/references/shift/helpers.md"
  ! grep -qF 'move the item to another host the contract lets helpers use' \
    "$PLUGIN/skills/nightshift/references/shift/helpers.md"
  grep -qF 'then the same lines in the contract, then the rules file'"'"'s' \
    "$PLUGIN/skills/nightshift/SKILL.md"
  grep -qF 'Decided: workers' "$PLUGIN/skills/plan/SKILL.md"
  grep -qF 'Write those lines only when the owner says yes' "$PLUGIN/skills/plan/SKILL.md"
  grep -qF 'not installed' "$PLUGIN/skills/plan/SKILL.md"
}

@test "a Worker, a Review of none and a Fallback keep host, model, effort and order" {
  got="$(awk -f "$AWK" <<'EOF'
Worker: ignored without a bullet
- Worker: Cursor, model grok-4.7, effort xhigh
- Review: none
- Fallback: codex model gpt-5 effort medium; then claude
- Worker: antigravity model sonnet
- Fallback: cursor model claude-opus-4-8[effort=high,fast=false]
EOF
)"
  want="$(printf '%s\n' \
    $'worker\tcursor\tgrok-4.7\txhigh' \
    $'review\tnone\t\t' \
    $'fallback\tcodex\tgpt-5\tmedium' \
    $'fallback\tclaude\t\t' \
    $'fallback\tcursor\tclaude-opus-4-8[effort=high,fast=false]\t\t')"
  [ "$got" = "$want" ]
}

@test "an item's fallback beats the contract, which beats workers.helper.fallback" {
  local w f got tried
  w="$(runs_site prec)"
  mkdir -p "$w/.nightshift/runs/prec"
  cat >"$w/.nightshift/runs/prec/punch-list.md" <<'EOF'
# Punch List — Prec

## Contract

- Worker: antigravity model sonnet effort low
- Fallback: codex model gpt-5 effort medium; cursor model grok-4.7 effort xhigh

## Gates

- Fallback: claude model should-not-count effort high

## Items

- [ ] **1. One.** <!-- id: ab12 -->
  - Verify: true
  - Worker: claude model sonnet effort high
  - Fallback: claude model sonnet effort high; antigravity model sonnet effort low
EOF
  f="$w/.nightshift/rules.json"
  jq '.workers.helper.fallback = [{"effort":"low","host":"Cursor","model":"grok-4.7"}]' "$f" >"$f.new"
  mv "$f.new" "$f"
  got="$(fallback_next "$w" "")"
  [ "$got" = "$(printf 'claude\tsonnet\thigh')" ]
  tried="$(printf 'claude\tsonnet\thigh')"
  got="$(fallback_next "$w" "$tried")"
  [ "$got" = "$(printf 'antigravity\tsonnet\tlow')" ]
  tried="$(printf 'claude\tsonnet\thigh;antigravity\tsonnet\tlow')"
  got="$(fallback_next "$w" "$tried")"
  [ -z "$got" ]
  cat >"$w/.nightshift/runs/prec/punch-list.md" <<'EOF'
# Punch List — Prec

## Contract

- Fallback: codex model gpt-5 effort medium; cursor model grok-4.7 effort xhigh

## Gates

- Fallback: claude model should-not-count effort high

## Items

- [ ] **1. One.** <!-- id: ab12 -->
  - Verify: true
EOF
  got="$(fallback_next "$w" "")"
  [ "$got" = "$(printf 'codex\tgpt-5\tmedium')" ]
  cat >"$w/.nightshift/runs/prec/punch-list.md" <<'EOF'
# Punch List — Prec

## Contract

- Work in the run.

## Items

- [ ] **1. One.** <!-- id: ab12 -->
  - Verify: true
EOF
  got="$(fallback_next "$w" "")"
  [ "$got" = "$(printf 'cursor\tgrok-4.7\tlow')" ]
}

@test "a fallback note names both launches and keeps an existing receipt's time" {
  local w file before after
  w="$(runs_site note)"
  mkdir -p "$w/.nightshift/runs/note"
  cat >"$w/.nightshift/runs/note/punch-list.md" <<'EOF'
# Punch List — Note

## Items

- [ ] **1. One.** <!-- id: ab12 -->
  - Verify: true
EOF
  NIGHTSHIFT_RUN=note bash -c '. "$1"; ns_item_fallback_note "$2" ab12 claude sonnet high codex gpt-5 medium' \
    _ "$LIB" "$w"
  file="$(grep -l -F 'took over.' "$w/.nightshift/runs/note/receipts/"*.md)"
  [ -n "$file" ]
  touch -t 202001010000.00 "$file"
  before="$(lib ns_mtime "$file")"
  NIGHTSHIFT_RUN=note bash -c '. "$1"; ns_item_fallback_note "$2" ab12 claude sonnet high codex gpt-5 medium' \
    _ "$LIB" "$w"
  after="$(lib ns_mtime "$file")"
  [ "$before" = "$after" ]
  [ "$(grep -c -F 'claude, model sonnet, effort high exited on a usage limit; codex, model gpt-5, effort medium took over.' "$file")" = 2 ]
}

@test "a usage limit hands the item to the next fallback host, and any other immediate exit does not" {
  local bin calls pids w from fm fe to tm te want_model
  bin="$BATS_TEST_TMPDIR/bin"
  calls="$BATS_TEST_TMPDIR/calls"
  pids="$BATS_TEST_TMPDIR/pids"
  export FAKE_AGENT_CALLS="$calls" FAKE_AGENT_PIDS="$pids"
  install_fakes "$bin"
  while IFS='|' read -r from fm fe to tm te; do
    : >"$calls"
    : >"$pids"
    w="$(helper_parent "pair-$from")"
    NS_TEST_W="$w"
    NS_TEST_H="export-csv-helper-ab12"
    printf '  - Worker: %s model %s effort %s\n  - Fallback: %s model %s effort %s\n' \
      "$from" "$fm" "$fe" "$to" "$tm" "$te" >>"$w/.nightshift/runs/export-csv/punch-list.md"
    run env -u NIGHTSHIFT_WATCH_AGENT -u NIGHTSHIFT_FALLBACK_TRIED -u NS_FAIL_TEXT \
      PATH="$bin:$PATH" FAKE_AGENT_CALLS="$calls" FAKE_AGENT_PIDS="$pids" \
      NS_FAIL_HOST="$from" NIGHTSHIFT_WORKER_SETTLE_SECONDS=1 \
      bash -c 'cd "$1" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$1" \
        bash "$2" --project "$1" --item ab12 --host "$3" --model "$4" --effort "$5" 3>&-' \
      _ "$w" "$START_HELPER" "$from" "$fm" "$fe"
    [ "$status" -eq 0 ] || { printf '%s\n' "$output"; return 1; }
    for _ in $(seq 1 50); do
      [ "$(wc -l <"$calls" | tr -d ' ')" -ge 2 ] && break
      sleep 0.1
    done
    [ "$(sed -n 1p "$calls")" = "$from" ]
    [ "$(sed -n 2p "$calls")" = "$to" ]
    grep -R -q -F "$from, model $fm, effort $fe exited on a usage limit; $to, model $tm, effort $te took over." \
      "$w/.nightshift/runs/export-csv/receipts" || { printf '%s\n' "$output"; return 1; }
    case "$to" in
      cursor) want_model="${tm}-${te}" ;;
      *) want_model="$tm" ;;
    esac
    grep -qx "host=$to" "$(helper_home "$w" helper ab12)/run/worker-result"
    grep -qx "model=$want_model" "$(helper_home "$w" helper ab12)/run/worker-result"
    grep -qx "effort=$te" "$(helper_home "$w" helper ab12)/run/worker-result"
    grep -q "left $from on a usage limit; $to took over" "$w/.nightshift/runs/export-csv/run/shift-log.md"
    stop_run_processes "$w" "$NS_TEST_H"
    NS_TEST_W=""
    NS_TEST_H=""
  done <<'PAIRS'
claude|sonnet|high|codex|gpt-5|medium
codex|gpt-5|medium|cursor|grok-4.7|xhigh
cursor|grok-4.7|xhigh|antigravity|sonnet|low
antigravity|sonnet|low|claude|sonnet|high
PAIRS

  : >"$calls"
  : >"$pids"
  w="$(helper_parent "pair-trust")"
  NS_TEST_W="$w"
  NS_TEST_H="export-csv-helper-ab12"
  printf '  - Fallback: codex model gpt-5 effort medium\n' >>"$w/.nightshift/runs/export-csv/punch-list.md"
  run env -u NIGHTSHIFT_WATCH_AGENT -u NIGHTSHIFT_FALLBACK_TRIED \
    PATH="$bin:$PATH" FAKE_AGENT_CALLS="$calls" FAKE_AGENT_PIDS="$pids" \
    NS_FAIL_HOST=claude NS_FAIL_TEXT="Workspace Trust Required" NIGHTSHIFT_WORKER_SETTLE_SECONDS=1 \
    bash -c 'cd "$1" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --item ab12 --host claude --model sonnet --effort high 3>&-' \
    _ "$w" "$START_HELPER"
  [ "$status" -eq 1 ] || { printf '%s\n' "$output"; return 1; }
  printf '%s\n' "$output" | grep -Fq 'Workspace Trust Required'
  printf '%s\n' "$output" | grep -F 'retry: ns start-helper --item ab12 --host claude --'
  ! printf '%s\n' "$output" | grep -Fq 'took over'
  [ "$(sed -n 1p "$calls")" = claude ]
  [ "$(wc -l <"$calls" | tr -d ' ')" = 1 ]
  helper_gone "$w" helper ab12
  stop_run_processes "$w" "$NS_TEST_H" || :
  NS_TEST_W=""
  NS_TEST_H=""
}
