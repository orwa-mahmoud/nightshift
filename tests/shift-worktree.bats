#!/usr/bin/env bats
# Shift worktrees: with shift.isolation worktree, Start gives the shift its own git worktree and
# branch, prepared and recorded as its work target. The owner's checkout, index and uncommitted
# edits are never touched, and ignored files stay out unless the owner lists them.

load helpers

PLUGIN="$BATS_TEST_DIRNAME/../plugins/nightshift"
LIB="$PLUGIN/lib/lib.sh"
PREFLIGHT="$PLUGIN/runtime/start-preflight.sh"

lib() { bash -c '. "$1"; shift; "$@"' _ "$LIB" "$@"; }

# site <name> [jq-filter] — a version-2 workspace beside its code repo, no shift armed, one open item,
# with the owner's shift block set by the filter. The repo ignores .env files and the owner has
# uncommitted work in it.
site() {
  local w
  w="$(new_workspace "$1")"
  rm -f "$w/.nightshift/.shift-armed"
  printf '2\n' >"$w/.nightshift/state-version"
  mkdir -p "$w/.nightshift/run"
  printf '# Punch List — Worktree trial\n\n## Items\n\n- [ ] **1. Change the app.**\n  - Verify: x\n  - Commit: `feat: x`\n' \
    >"$w/.nightshift/punch-list.md"
  printf 'app\n' >"$w/repo/app.txt"
  printf '.env*\n' >"$w/repo/.gitignore"
  git -C "$w/repo" add app.txt .gitignore
  git -C "$w/repo" commit -q -m app
  printf 'SECRET=real\n' >"$w/repo/.env"
  printf 'SECRET=test\n' >"$w/repo/.env.test"
  printf 'owner work in progress\n' >>"$w/repo/app.txt"
  jq "${2:-.}" "$w/.nightshift/rules.json" >"$w/.nightshift/rules.json.tmp"
  mv "$w/.nightshift/rules.json.tmp" "$w/.nightshift/rules.json"
  bash "$PREFLIGHT" --project "$w" --phase snapshot >/dev/null
  printf '%s' "$w"
}

@test "isolation none, or no setting, leaves the shift in the work target" {
  w="$(site plain)"
  # The phase reports the host the environment names. This case is the one that names none.
  run env -u NIGHTSHIFT_HOST \
    -u CURSOR_AGENT -u CURSOR_PROJECT_DIR -u CURSOR_PLUGIN_ROOT -u CURSOR_VERSION -u CURSOR_TRACE_ID \
    -u CODEX_PROJECT_DIR -u CODEX_HOME -u CODEX_SANDBOX -u CODEX_SANDBOX_MODE -u CODEX_THREAD_ID -u CODEX_SESSION_ID \
    -u CLAUDE_PROJECT_DIR -u CLAUDECODE -u CLAUDE_PLUGIN_ROOT \
    -u ANTIGRAVITY_AGENT -u ANTIGRAVITY_CONVERSATION_ID \
    bash "$PREFLIGHT" --project "$w" --phase worktree
  [ "$status" -eq 0 ]
  [ "$output" = 'ok host unknown
ok workspace '"$(cd -P "$w" && pwd)"'
ok worktree none - the shift works in the work target itself' ] || { echo "$output"; return 1; }
  [ "$(lib ns_work_target "$w")" = "$(cd -P "$w/repo" && pwd)" ]
  [ ! -e "$w/.nightshift/worktrees" ]
}

@test "isolation worktree gives the shift its own prepared worktree and branch, and the checkout stays as it was" {
  w="$(site isolated '.shift.isolation = "worktree" | .shift.copyIn = [".env.test"] | .shift.prepare = "touch prepared"')"
  head_before="$(git -C "$w/repo" rev-parse HEAD)"
  status_before="$(git -C "$w/repo" status --porcelain)"
  run bash "$PREFLIGHT" --project "$w" --phase worktree
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  id="$(lib ns_policy_shift_id "$w")"
  wt="$(cd -P "$w" && pwd)/.nightshift/worktrees/$id"
  branch="shift/$(date +%Y-%m-%d)-worktree-trial"
  [[ "${lines[2]}" == "ok worktree $wt branch $branch from ${head_before:0:7} - work there"* ]] || { echo "$output"; return 1; }
  [ "$(git -C "$wt" rev-parse --abbrev-ref HEAD)" = "$branch" ]
  [ -f "$wt/prepared" ]
  [ -f "$wt/.env.test" ]
  [ ! -e "$wt/.env" ]
  [ "$(cat "$wt/app.txt")" = app ]
  [ "$(lib ns_work_target "$w")" = "$(cd -P "$wt" && pwd)" ]
  [ "$(lib ns_owner_work_target "$w")" = "$(cd -P "$w/repo" && pwd)" ]
  [ "$(lib ns_shift_worktree_field "$w" base)" = "$head_before" ]
  # A commit on the shift lands on its branch; the owner's checkout keeps its HEAD, index and edit.
  printf 'shift change\n' >"$wt/app.txt"
  git -C "$wt" -c user.name=t -c user.email=t@example.com commit -q -am 'feat: x'
  [ "$(git -C "$w/repo" rev-parse HEAD)" = "$head_before" ]
  [ "$(git -C "$w/repo" status --porcelain)" = "$status_before" ]
  grep -q 'owner work in progress' "$w/repo/app.txt"
  # Running the phase again keeps the same worktree.
  run bash "$PREFLIGHT" --project "$w" --phase worktree
  [[ "${lines[2]}" == "ok worktree $wt branch $branch - this shift's worktree, kept" ]] || { echo "$output"; return 1; }
}

@test "a prepare that fails leaves the worktree so the same phase can finish it" {
  w="$(site failing '.shift.isolation = "worktree" | .shift.prepare = "test -f repaired"')"
  run bash "$PREFLIGHT" --project "$w" --phase worktree
  [ "$status" -eq 1 ]
  [[ "$output" == *'refuse worktree prepare exited 1 in '* ]] || { echo "$output"; return 1; }
  [[ "$output" == *'repair read the output above, fix the failure in '*'then run the worktree phase again; nothing was armed'* ]] || { echo "$output"; return 1; }
  [ ! -e "$w/.nightshift/run/shift-worktree" ]
  id="$(lib ns_policy_shift_id "$w")"
  wt="$(cd -P "$w" && pwd)/.nightshift/worktrees/$id"
  branch="shift/$(date +%Y-%m-%d)-worktree-trial"
  [ -d "$wt" ]
  [ "$(git -C "$wt" rev-parse --abbrev-ref HEAD)" = "$branch" ]
  git -C "$w/repo" show-ref --verify --quiet "refs/heads/$branch"
  [ ! -e "$w/.nightshift/.shift-armed" ] && [ ! -e "$w/.nightshift/run/.shift-armed" ]
  printf 'ok\n' >"$wt/repaired"
  run bash "$PREFLIGHT" --project "$w" --phase worktree
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [[ "$output" == *"ok worktree $wt branch $branch from "* ]] || { echo "$output"; return 1; }
  [ "$(git -C "$w/repo" worktree list | wc -l | tr -d ' ')" -eq 2 ]
  [ ! -e "${wt}-2" ]
}

@test "a session already in a linked worktree of the work target gets no second one" {
  w="$(site hosted '.shift.isolation = "worktree"')"
  git -C "$w/repo" worktree add -q -b host-made "$w/host-wt"
  printf '%s\n' "$(cd -P "$w/host-wt" && pwd)" >"$w/.nightshift/run/work-target"
  run bash "$PREFLIGHT" --project "$w" --phase worktree
  [ "$status" -eq 0 ]
  [ "${lines[2]}" = "ok worktree host $(cd -P "$w/host-wt" && pwd) - this session already works in its own worktree" ] || { echo "$output"; return 1; }
  [ ! -e "$w/.nightshift/worktrees" ]
}

@test "a worktree record left by another shift is never followed" {
  w="$(site stale '.shift.isolation = "worktree"')"
  bash "$PREFLIGHT" --project "$w" --phase worktree >/dev/null
  sed -i.bak 's/^shift=.*/shift=someothershift/' "$w/.nightshift/run/shift-worktree"
  [ "$(lib ns_work_target "$w")" = "$(cd -P "$w/repo" && pwd)" ]
}

@test "artifact mode ignores the setting" {
  w="$(site artifact '.shift.isolation = "worktree"')"
  printf 'artifact\n' >"$w/.nightshift/run/work-mode"
  run bash "$PREFLIGHT" --project "$w" --phase worktree
  [ "$status" -eq 0 ]
  [ "${lines[2]}" = 'ok worktree not-applicable - artifact mode works in its folder' ]
}

@test "the shift setting reaches the policy snapshot with its shipped defaults" {
  w="$(site defaults)"
  [ "$(lib ns_policy_pref "$w" shift isolation)" = none ]
  [ "$(lib ns_policy_pref "$w" shift worktreeRoot)" = .nightshift/worktrees ]
  [ "$(lib ns_policy_pref "$w" shift copyIn)" = '[]' ]
}

@test "Status, the morning page and Archive follow the shift's worktree, and Archive never deletes the branch" {
  w="$(site lifecycle '.shift.isolation = "worktree"')"
  bash "$PREFLIGHT" --project "$w" --phase worktree >/dev/null
  id="$(lib ns_policy_shift_id "$w")"
  wt="$(lib ns_shift_worktree_field "$w" path)"
  branch="$(lib ns_shift_worktree_field "$w" branch)"
  base="$(lib ns_shift_worktree_field "$w" base)"
  repo="$(cd -P "$w/repo" && pwd)"
  printf 'feature\n' >"$wt/feature.txt"
  git -C "$wt" add feature.txt
  git -C "$wt" -c user.name=t -c user.email=t@example.com commit -q -m 'feat: feature'
  run bash "$PLUGIN/runtime/status.sh" --project "$w"
  [[ "$output" == *"isolation worktree, branch $branch"* ]] || { echo "$output"; return 1; }
  run bash "$PLUGIN/runtime/morning-receipt.sh" --project "$w"
  [[ "$output" == *"- Isolation: worktree, branch $branch from ${base:0:7}"* ]] || { echo "$output"; return 1; }
  [[ "$output" == *"- Branch: 1 file changed, 1 insertion(+)"* ]] || { echo "$output"; return 1; }
  [[ "$output" == *"- Merge: git -C \"$repo\" merge --ff-only $branch"* ]] || { echo "$output"; return 1; }
  # The shift ends. Unmerged, the worktree stays and is named.
  lib ns_ended_record "$w/.nightshift" "$id" archive date
  run bash "$PLUGIN/runtime/archive-receipts.sh" --project "$w"
  [ "$status" -eq 0 ]
  [[ "$output" == *"kept the shift worktree $wt: branch $branch is not merged into $repo"* ]] || { echo "$output"; return 1; }
  [ -d "$wt" ]
  # Merged, the folder goes and the branch stays.
  git -C "$repo" stash -q
  git -C "$repo" merge -q --ff-only "$branch"
  git -C "$repo" stash pop -q
  run bash "$PLUGIN/runtime/archive-receipts.sh" --project "$w"
  [[ "$output" == *"removed the shift worktree $wt; branch $branch is merged and kept"* ]] || { echo "$output"; return 1; }
  [ ! -e "$wt" ]
  git -C "$repo" show-ref --verify --quiet "refs/heads/$branch"
  [ ! -e "$w/.nightshift/run/shift-worktree" ]
  grep -q 'owner work in progress' "$w/repo/app.txt"
}

@test "artifact mode says in Status that isolation does not apply" {
  w="$(site artifact-status '.shift.isolation = "worktree"')"
  printf 'artifact\n' >"$w/.nightshift/run/work-mode"
  run bash "$PLUGIN/runtime/status.sh" --project "$w"
  [[ "$output" == *'isolation not-applicable (artifact mode)'* ]] || { echo "$output"; return 1; }
}

@test "the workspace link a revival writes into a worktree is excluded where git reads excludes" {
  w="$(site link '.shift.isolation = "worktree"')"
  bash "$PREFLIGHT" --project "$w" --phase worktree >/dev/null
  wt="$(lib ns_shift_worktree_field "$w" path)"
  lib ns_ensure_work_target_link "$w"
  [ -f "$wt/.nightshift-link" ]
  [ -z "$(git -C "$wt" status --porcelain -- .nightshift-link)" ]
}

@test "the shift skill stages only the item's own paths" {
  grep -qF 'Stage only the paths this item changed, by name, and never commit the owner'"'"'s' \
    "$PLUGIN/skills/nightshift/SKILL.md"
  grep -qF 'pre-existing edits.' "$PLUGIN/skills/nightshift/SKILL.md"
  grep -qF 'start-preflight --phase worktree' "$PLUGIN/skills/start/SKILL.md"
}

# ---------------------------------------------------------------- named runs
START_RUN="$PLUGIN/runtime/start-run.sh"

start_run() { # <workspace> <plan> [extra args]
  local w="$1" plan="$2"
  shift 2
  (cd "$w" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$w" \
    bash "$START_RUN" --project "$w" --plan "$plan" --host claude "$@")
}

# fake_agent — a headless worker stand-in: records where it runs, its run and its lease, then stays
# alive long enough to be found. Echoes its path.
fake_agent() {
  local bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/fake-agent" <<'STUB'
#!/usr/bin/env bash
printf '%s|%s|%s|%s\n' "$PWD" "$NIGHTSHIFT_RUN" "$NIGHTSHIFT_LEASE_GENERATION" "$NIGHTSHIFT_LEASE_NONCE" >>"$FAKE_AGENT_CALLS"
sleep 30
STUB
  chmod +x "$bin/fake-agent"
  printf '%s' "$bin/fake-agent"
}

# stop_run_processes <workspace> <run> — the run's watchman and worker, ended after the test.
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

@test "two plans started from a dirty owner checkout get two run folders and two worktrees" {
  w="$(runs_site "two plans")"
  before="$(owner_state "$w/repo")"
  run start_run "$w" "Export CSV"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'ok run export-csv'
  run start_run "$w" "Dark mode"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qx 'ok run dark-mode'
  [ -f "$w/.nightshift/runs/export-csv/punch-list.md" ]
  [ -f "$w/.nightshift/runs/dark-mode/punch-list.md" ]
  [ ! -e "$w/.nightshift/staging/plans/export-csv.md" ]
  [ ! -e "$w/.nightshift/staging/plans/dark-mode.md" ]
  # Each run works in its own worktree, on its own branch.
  [ "$(git -C "$w/repo" worktree list | wc -l | tr -d ' ')" = 3 ]
  git -C "$w/repo" show-ref --verify --quiet "refs/heads/shift/$(date +%Y-%m-%d)-export-csv"
  git -C "$w/repo" show-ref --verify --quiet "refs/heads/shift/$(date +%Y-%m-%d)-dark-mode"
  [ "$(NIGHTSHIFT_RUN=export-csv lib ns_work_target "$w")" != "$(NIGHTSHIFT_RUN=dark-mode lib ns_work_target "$w")" ]
  # The owner's checkout, index and files are exactly as they were.
  [ "$(owner_state "$w/repo")" = "$before" ]
  # Each run's rules give it its worktree; the shared rules are unchanged.
  [ "$(jq -r .shift.isolation "$w/.nightshift/runs/export-csv/rules.json")" = worktree ]
  [ "$(jq -r .shift.isolation "$w/.nightshift/rules.json")" = none ]
}

@test "a taken branch name gets the next free suffix and the old branch stays" {
  w="$(runs_site "taken branch")"
  git -C "$w/repo" branch "shift/$(date +%Y-%m-%d)-export-csv"
  before="$(owner_state "$w/repo")"
  run start_run "$w" "Export CSV"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'already exists - using '
  printf '%s\n' "$output" | grep -q 'leaving the old work in place'
  git -C "$w/repo" show-ref --verify --quiet "refs/heads/shift/$(date +%Y-%m-%d)-export-csv"
  git -C "$w/repo" show-ref --verify --quiet "refs/heads/shift/$(date +%Y-%m-%d)-export-csv-2"
  [ ! -e "$w/.nightshift/staging/plans/export-csv.md" ]
  [ "$(owner_state "$w/repo")" = "$before" ]
  grep -q 'leaving the old work in place' "$w/.nightshift/runs/export-csv/run/shift-log.md"
}

@test "a blocked worktree folder leaves the plan staged, and clearing it finishes the same run" {
  w="$(runs_site "blocked worktree")"
  before="$(owner_state "$w/repo")"
  : >"$w/.nightshift/worktrees"
  run start_run "$w" "Export CSV"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q '^refuse worktree '
  [ -f "$w/.nightshift/staging/plans/export-csv.md" ]
  [ "$(git -C "$w/repo" worktree list | wc -l | tr -d ' ')" = 1 ]
  [ "$(owner_state "$w/repo")" = "$before" ]
  rm -f "$w/.nightshift/worktrees"
  run start_run "$w" "Export CSV"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ "$(ls "$w/.nightshift/runs")" = export-csv ]
  [ ! -e "$w/.nightshift/staging/plans/export-csv.md" ]
}

@test "a worktree run's permissions verdict names the settings its worker reads" {
  w="$(runs_site "permissions")"
  export CLAUDE_CONFIG_DIR="$BATS_TEST_TMPDIR/claude-config"
  mkdir -p "$CLAUDE_CONFIG_DIR"
  repo="$(cd -P "$w/repo" && pwd)"
  # Before the worktree exists, the worker will read the settings committed in the checkout.
  run start_run "$w" "Export CSV"
  [ "$status" -eq 0 ]
  printf '%s\n' "$output" | grep -qF "warn permissions no frictionless grant in the new worktree's .claude (committed in $repo) or $CLAUDE_CONFIG_DIR/settings.json" ||
    { echo "$output"; return 1; }
  # Started again, the run's worktree is where the worker reads; the workspace's .claude is not.
  mkdir -p "$w/.claude"
  printf '{"permissions":{"defaultMode":"bypassPermissions"}}\n' >"$w/.claude/settings.local.json"
  run start_run "$w" "Export CSV"
  [ "$status" -eq 0 ]
  wt="$(NIGHTSHIFT_RUN=export-csv lib ns_work_target "$w")"
  printf '%s\n' "$output" | grep -qF "warn permissions no frictionless grant in $wt/.claude or" || { echo "$output"; return 1; }
  mkdir -p "$wt/.claude"
  printf '{"permissions":{"allow":["Edit"]}}\n' >"$wt/.claude/settings.local.json"
  run start_run "$w" "Export CSV"
  ! printf '%s\n' "$output" | grep -q '^warn permissions' || { echo "$output"; return 1; }
  # A grant committed in the checkout reaches a new worktree.
  mkdir -p "$w/repo/.claude"
  printf '{"permissions":{"allow":["Edit"]}}\n' >"$w/repo/.claude/settings.json"
  # -f: a developer's global excludes file may ignore .claude.
  git -C "$w/repo" add -f .claude/settings.json
  git -C "$w/repo" commit -q -m settings
  run start_run "$w" "Dark mode"
  [ "$status" -eq 0 ]
  ! printf '%s\n' "$output" | grep -q '^warn permissions' || { echo "$output"; return 1; }
}

# A background start leaves a worker and a watchman running; each call closes Bats's descriptor 3 so
# those processes do not hold the test open.
@test "a background start cut short after its run folder exists, then retried, leaves exactly one worker" {
  w="$(runs_site "background run")"
  agent="$(fake_agent)"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  # The worker cannot start: the run folder and its punch list exist, the plan stays staged, and
  # nothing is armed.
  run env NIGHTSHIFT_WATCH_AGENT="$BATS_TEST_TMPDIR/bin/missing-agent" bash -c '
    cd "$1" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --plan "Dark mode" --host claude --background' _ "$w" "$START_RUN" 3>&-
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q '^refuse worker .*missing-agent is not installed'
  [ -f "$w/.nightshift/runs/dark-mode/punch-list.md" ]
  [ -f "$w/.nightshift/staging/plans/dark-mode.md" ]
  [ ! -e "$w/.nightshift/runs/dark-mode/run/.shift-armed" ]
  # Retried with a worker that starts: one worker, in the run's worktree, holding the run's lease.
  for _ in 1 2; do
    run env NIGHTSHIFT_WATCH_AGENT="$agent" bash -c '
      cd "$1" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$1" \
        bash "$2" --project "$1" --plan "Dark mode" --host claude --background' _ "$w" "$START_RUN" 3>&-
    [ "$status" -eq 0 ]
  done
  printf '%s\n' "$output" | grep -q '^ok worker already running for dark-mode'
  sleep 1
  stop_run_processes "$w" dark-mode
  [ "$(wc -l <"$FAKE_AGENT_CALLS" | tr -d ' ')" = 1 ]
  IFS='|' read -r where run_name generation nonce <"$FAKE_AGENT_CALLS"
  [ "$run_name" = dark-mode ]
  [ "$where" = "$(NIGHTSHIFT_RUN=dark-mode lib ns_work_target "$w")" ]
  # The host names the worker's worktree as its project; the worktree leads its hooks back to the
  # workspace, and git does not see the link as a change.
  [ "$(lib ns_workspace_root "$where")" = "$w" ]
  [ -z "$(git -C "$where" status --porcelain)" ]
  [ "$generation" = "$(sed -n 3p "$w/.nightshift/runs/dark-mode/run/.shift-lease")" ]
  [ "$nonce" = "$(sed -n 4p "$w/.nightshift/runs/dark-mode/run/.shift-lease")" ]
  [ -f "$w/.nightshift/runs/dark-mode/run/.shift-armed" ]
  [ ! -e "$w/.nightshift/staging/plans/dark-mode.md" ]
}

@test "a background worker in a worktree is given the workspace that holds its run folder" {
  w="$(runs_site "added folder")"
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  cat >"$BATS_TEST_TMPDIR/bin/claude" <<'STUB'
#!/usr/bin/env bash
printf '%s|%s\n' "$PWD" "$*" >>"$FAKE_AGENT_CALLS"
sleep 30
STUB
  chmod +x "$BATS_TEST_TMPDIR/bin/claude"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  run env PATH="$BATS_TEST_TMPDIR/bin:$PATH" bash -c '
    cd "$1" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID -u NIGHTSHIFT_WATCH_AGENT CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --plan "Dark mode" --host claude --background' _ "$w" "$START_RUN" 3>&-
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  sleep 1
  stop_run_processes "$w" dark-mode
  IFS='|' read -r where args <"$FAKE_AGENT_CALLS"
  [ "$where" = "$(NIGHTSHIFT_RUN=dark-mode lib ns_work_target "$w")" ]
  # The session is named in advance, so its transcript can be found once the worker ends.
  session="$(sed -n 's/^session=//p' "$w/.nightshift/runs/dark-mode/run/worker-result")"
  [ -n "$session" ]
  case "$args" in "--add-dir $(cd -P "$w" && pwd) --session-id $session -p "*) ;; *) echo "$args"; return 1 ;; esac
}

@test "a background worker that exits at once is reported with its own last words, and nothing stays armed" {
  w="$(runs_site "worker exits")"
  mkdir -p "$BATS_TEST_TMPDIR/bin"
  printf '#!/usr/bin/env bash\nprintf "Workspace Trust Required\\nPass --trust if you trust this directory\\n"\nexit 1\n' \
    >"$BATS_TEST_TMPDIR/bin/untrusted-agent"
  chmod +x "$BATS_TEST_TMPDIR/bin/untrusted-agent"
  mkdir -p "$BATS_TEST_TMPDIR/claude-config"
  run env NIGHTSHIFT_WATCH_AGENT="$BATS_TEST_TMPDIR/bin/untrusted-agent" NIGHTSHIFT_WORKER_SETTLE_SECONDS=2 \
    CLAUDE_CONFIG_DIR="$BATS_TEST_TMPDIR/claude-config" bash -c '
    cd "$1" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --plan "Dark mode" --host claude --background' _ "$w" "$START_RUN" 3>&-
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -qx 'refuse worker the claude CLI exited at once: Workspace Trust Required Pass --trust if you trust this directory' ||
    { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'read the message and the CLI'"'"'s --help, add the option after --, and retry: ns start-run ' ||
    { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q -- '--background --' || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qx 'warn permissions in the background nobody can answer a prompt: the first one stops the worker at once'
  ! printf '%s\n' "$output" | grep -q '^ok worker started' || false
  [ ! -e "$w/.nightshift/runs/dark-mode/run/.shift-armed" ]
  [ ! -e "$w/.nightshift/runs/dark-mode/run/.watchman" ]
}

@test "a background CLI that refuses without an option starts once it is passed, and a launch with none adds nothing" {
  w="$(runs_site "worker option")"
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/claude" <<'STUB'
#!/usr/bin/env bash
{
  printf -- '---\n'
  printf '%s\n' "$@"
} >>"$FAKE_AGENT_CALLS"
trusted=0
for arg in "$@"; do [ "$arg" = "--trust" ] && trusted=1; done
if [ "$trusted" -eq 0 ]; then
  printf 'Workspace Trust Required\nPass --trust if you trust this directory\n' >&2
  exit 1
fi
sleep 30
STUB
  chmod +x "$bin/claude"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  unset NIGHTSHIFT_WATCH_AGENT
  export PATH="$bin:$PATH"
  export NIGHTSHIFT_WORKER_SETTLE_SECONDS=1
  run start_run "$w" "Dark mode" --background
  [ "$status" -eq 1 ] || { echo "$output"; return 1; }
  awk '
    /^---$/ { n++; c = 0; next }
    n == 1 { c++; line[c] = $0 }
    END {
      if (c < 2) exit 1
      if (line[c - 1] != "-p") exit 1
      for (i = 1; i <= c; i++) if (line[i] == "--trust") exit 1
    }
  ' "$FAKE_AGENT_CALLS"
  run start_run "$w" "Dark mode" --background -- --trust
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  awk '
    /^---$/ { n++; c = 0; next }
    n == 2 { c++; line[c] = $0 }
    END {
      if (c < 2) exit 1
      if (line[c - 1] != "--trust") exit 1
      if (line[c] == "") exit 1
    }
  ' "$FAKE_AGENT_CALLS"
  stop_run_processes "$w" dark-mode
}

# stop_shift <workspace> — end the shift as clock-out does after a stop-work order: the policy is
# archived, the ending names the shift, and STOP stays behind.
stop_shift() {
  local w="$1" id
  id="$(lib ns_policy_shift_id "$w")"
  lib ns_ended_record "$w/.nightshift" "$id" archive date >/dev/null
  bash "$PLUGIN/runtime/shift-policy.sh" --project "$w" archive >/dev/null
  : >"$(lib ns_layout_path "$w/.nightshift" stop)"
}

@test "a stopped shift started again keeps its worktree, its branch, its commits and its file map" {
  w="$(site resumed '.shift.isolation = "worktree" | .receipts.evidence.fileMap = "on"')"
  bash "$PREFLIGHT" --project "$w" --phase worktree >/dev/null
  wt="$(lib ns_shift_worktree_field "$w" path)"
  branch="$(lib ns_shift_worktree_field "$w" branch)"
  base="$(lib ns_filemap_field "$w" base)"
  [ -n "$base" ]
  printf 'shift change\n' >"$wt/app.txt"
  git -C "$wt" -c user.name=t -c user.email=t@example.com commit -q -am 'feat: x'
  work="$(git -C "$wt" rev-parse HEAD)"
  stop_shift "$w"
  run bash "$PREFLIGHT" --project "$w" --host claude
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  bash "$PREFLIGHT" --project "$w" --phase snapshot >/dev/null
  run bash "$PREFLIGHT" --project "$w" --phase worktree
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [[ "${lines[2]}" == "ok worktree $wt branch $branch - this shift's worktree, kept" ]] || { echo "$output"; return 1; }
  # The record and the file map now name the new shift, and the map still starts where the shift did.
  id="$(lib ns_policy_shift_id "$w")"
  [ "$(lib ns_shift_worktree_field "$w" shift)" = "$id" ]
  [ "$(lib ns_filemap_field "$w" shift)" = "$id" ]
  [ "$(lib ns_filemap_field "$w" base)" = "$base" ]
  [ "$(git -C "$wt" rev-parse HEAD)" = "$work" ]
  [ "$(lib ns_work_target "$w")" = "$wt" ]
}

@test "a run stopped part way is finished by start-run on the same worktree and branch" {
  w="$(runs_site "resumed run")"
  run start_run "$w" "Export CSV"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  wt="$(NIGHTSHIFT_RUN=export-csv lib ns_shift_worktree_field "$w" path)"
  printf 'run change\n' >"$wt/run.txt"
  git -C "$wt" add run.txt
  git -C "$wt" -c user.name=t -c user.email=t@example.com commit -q -m 'feat: run'
  NIGHTSHIFT_RUN=export-csv stop_shift "$w"
  run start_run "$w" "Export CSV"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qxF "ok worktree $wt branch shift/$(date +%Y-%m-%d)-export-csv - this shift's worktree, kept" ||
    { echo "$output"; return 1; }
  [ "$(git -C "$w/repo" worktree list | wc -l | tr -d ' ')" = 2 ]
  [ -f "$wt/run.txt" ]
}

START_HELPER="$PLUGIN/runtime/start-helper.sh"

# helper_home <workspace> <role> <item> — the folder start-helper gives that run, inside the shift.
helper_home() { printf '%s/.nightshift/runs/export-csv/helpers/%s-%s' "$1" "$2" "$3"; }

# helper_gone <workspace> <role> <item> — the helper is neither inside the shift nor beside it.
helper_gone() {
  [ ! -e "$1/.nightshift/runs/export-csv-$2-$3" ]
  [ ! -e "$(helper_home "$1" "$2" "$3")" ]
}

# helper_parent <name> — a runs site whose "Export CSV" run is on shift in its own worktree, with
# one commit of its own and its item's id set to ab12. Echoes the workspace.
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

start_helper() { # <workspace> [extra args]
  local w="$1"
  shift
  (cd "$w" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$w" \
    bash "$START_HELPER" --project "$w" --host claude "$@" 3>&-)
}

# helper_agent — a headless worker stand-in that records where it runs, its run and its pid, then
# stays alive long enough to be found. Echoes its path.
helper_agent() {
  local bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/helper-agent" <<'STUB'
#!/usr/bin/env bash
printf '%s|%s|%s\n' "$PWD" "$NIGHTSHIFT_RUN" "$$" >>"$FAKE_AGENT_CALLS"
sleep 30
STUB
  chmod +x "$bin/helper-agent"
  printf '%s' "$bin/helper-agent"
}

# finish_agent — a stand-in CLI that exits with FAKE_AGENT_CODE once FAKE_AGENT_RELEASE exists.
finish_agent() {
  local bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/finish-agent" <<'SH'
#!/usr/bin/env bash
for ((attempt = 0; attempt < 400; attempt++)); do
  if [ -f "$FAKE_AGENT_RELEASE" ]; then
    exit "${FAKE_AGENT_CODE:-1}"
  fi
  sleep 0.05
done
exit 1
SH
  chmod +x "$bin/finish-agent"
  printf '%s' "$bin/finish-agent"
}

@test "a helper starts at the parent's current commit and reads the parent's contract, deadline and policy" {
  w="$(helper_parent "helper start")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  printf '%s\n' "$(($(date +%s) + 3600))" >"$w/.nightshift/runs/export-csv/run/deadline"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qx 'ok helper export-csv-helper-ab12'
  h=export-csv-helper-ab12
  hd="$(helper_home "$w" helper ab12)"
  [ -d "$hd" ]
  [ ! -e "$w/.nightshift/runs/$h" ]
  run bash -c '. "$1"; . "$2"; NS="$3"; PROJECT_DIR="$4"; canon=""; ns_hardhat_canon_set canon "$5" && ns_hardhat_control_dir_hit "$canon"' \
    _ "$LIB" "$PLUGIN/hooks/shared/hardhat-core.sh" "$w/.nightshift" "$w" "$hd"
  [ "$status" -eq 0 ]
  [ "$(sed -n 's/^parent=//p' "$hd/run/helper")" = export-csv ]
  [ "$(sed -n 's/^item=//p' "$hd/run/helper")" = ab12 ]
  # Its own worktree and branch, made from the commit the parent's worktree stands on.
  pwt="$(NIGHTSHIFT_RUN=export-csv lib ns_work_target "$w")"
  hwt="$(NIGHTSHIFT_RUN=$h lib ns_work_target "$w")"
  [ "$hwt" != "$pwt" ]
  [ "$(git -C "$hwt" rev-parse HEAD)" = "$(git -C "$pwt" rev-parse HEAD)" ]
  [ "$(git -C "$hwt" symbolic-ref --short HEAD)" = "$(git -C "$pwt" symbolic-ref --short HEAD)-helper-ab12" ]
  [ -f "$hwt/parent.txt" ]
  # The parent's contract, deadline and policy are what it reads; none is copied into its folder.
  for k in punch-list deadline shift-policy; do
    [ "$(NIGHTSHIFT_RUN=$h lib ns_layout_path "$w/.nightshift" "$k")" = "$(NIGHTSHIFT_RUN=export-csv lib ns_layout_path "$w/.nightshift" "$k")" ]
  done
  [ ! -e "$hd/punch-list.md" ] && [ ! -e "$hd/run/deadline" ] && [ ! -e "$hd/run/shift-policy.json" ]
  [ "$(NIGHTSHIFT_RUN=$h lib ns_policy_shift_id "$w")" = "$(NIGHTSHIFT_RUN=export-csv lib ns_policy_shift_id "$w")" ]
  run env NIGHTSHIFT_RUN=$h bash "$PLUGIN/runtime/punch-list.sh" --project "$w" item ab12
  printf '%s\n' "$output" | grep -qF 'Do Export CSV.'
  # The worker runs in the helper's worktree, on the helper's run.
  sleep 1
  stop_run_processes "$w" "$h"
  IFS='|' read -r where run_name _ <"$FAKE_AGENT_CALLS"
  [ "$where" = "$hwt" ]
  [ "$run_name" = "$h" ]
  grep -qF "helper $h started on item ab12" "$w/.nightshift/runs/export-csv/run/shift-log.md"
}

@test "a missing helper executable leaves the item retryable" {
  w="$(helper_parent "missing host")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  export NIGHTSHIFT_WATCH_AGENT="$BATS_TEST_TMPDIR/absent-host"
  run start_helper "$w" --item ab12
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'is not installed or not on PATH'
  helper_gone "$w" helper ab12
  [ "$(git -C "$w/repo" worktree list --porcelain | grep -c '^worktree ')" -eq 2 ]

  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  stop_run_processes "$w" export-csv-helper-ab12
}

@test "competing helper launches keep one worker and preserve its lease and result" {
  w="$(helper_parent "concurrent launch")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  export NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WORKER_SETTLE_SECONDS=0
  export CLAIM_SYNC="$BATS_TEST_TMPDIR/claim"
  export CLAIM_TARGET="$(helper_home "$w" helper ab12)"
  export REAL_MKDIR="$(command -v mkdir)"
  mkdir -p "$CLAIM_SYNC"
  cat >"$BATS_TEST_TMPDIR/bin/mkdir" <<'SH'
#!/usr/bin/env bash
# Let both launchers reach folder creation, then let one complete before the other resumes.
if [ "$1" = "$CLAIM_TARGET" ] || { [ "$1" = -p ] && [ "${2-}" = "$CLAIM_TARGET" ]; }; then
  : >"$CLAIM_SYNC/arrived-$LAUNCH"
  if [ "$LAUNCH" = first ]; then wait_for=arrived-second; else wait_for=finished-first; fi
  for ((i = 0; i < 300; i++)); do
    [ ! -f "$CLAIM_SYNC/$wait_for" ] || break
    sleep 0.05
  done
  [ -f "$CLAIM_SYNC/$wait_for" ] || exit 1
fi
exec "$REAL_MKDIR" "$@"
SH
  chmod +x "$BATS_TEST_TMPDIR/bin/mkdir"
  export PATH="$BATS_TEST_TMPDIR/bin:$PATH"
  (
    export LAUNCH=first
    rc=0
    start_helper "$w" --item ab12 || rc=$?
    if [ "$rc" -eq 0 ]; then
      cp "$CLAIM_TARGET/run/.shift-lease" "$CLAIM_SYNC/lease"
      cp "$CLAIM_TARGET/run/worker-result" "$CLAIM_SYNC/result"
    fi
    : >"$CLAIM_SYNC/finished-first"
    exit "$rc"
  ) >"$CLAIM_SYNC/first.out" 2>&1 &
  first=$!
  (export LAUNCH=second; start_helper "$w" --item ab12) >"$CLAIM_SYNC/second.out" 2>&1 &
  second=$!
  wait "$first" || { cat "$CLAIM_SYNC/first.out"; return 1; }
  rc=0
  wait "$second" || rc=$?
  for ((i = 0; i < 30; i++)); do
    [ ! -s "$FAKE_AGENT_CALLS" ] || break
    sleep 0.1
  done
  stop_run_processes "$w" export-csv-helper-ab12
  while IFS='|' read -r where name pid; do
    kill "$pid" 2>/dev/null || :
  done <"$FAKE_AGENT_CALLS"
  [ "$rc" -eq 1 ] || { cat "$CLAIM_SYNC/second.out"; return 1; }
  [ "$(wc -l <"$FAKE_AGENT_CALLS" | tr -d ' ')" -eq 1 ]
  grep -q 'already exists' "$CLAIM_SYNC/second.out"
  cmp "$CLAIM_SYNC/lease" "$CLAIM_TARGET/run/.shift-lease"
  # Stop can append exit details after startup, so compare the original launch fields.
  head -n "$(wc -l <"$CLAIM_SYNC/result" | tr -d ' ')" "$CLAIM_TARGET/run/worker-result" | cmp "$CLAIM_SYNC/result" -
  [ "$(git -C "$w/repo" worktree list --porcelain | grep -c '^worktree ')" -eq 3 ]
}

@test "a helper writes into its parent's records and works only its own item" {
  w="$(helper_parent "helper records")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  punch="$w/.nightshift/runs/export-csv/punch-list.md"
  printf -- '- [ ] **2. Import CSV.** <!-- id: cd34 -->\n  - Do Import CSV.\n' >>"$punch"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  hd="$(helper_home "$w" helper ab12)"
  # Its receipt, evidence, snags, parked decisions and shift-log lines are the parent's files.
  for k in receipts receipts-index evidence snag-log parking-lot shift-log; do
    [ "$(NIGHTSHIFT_RUN=$h lib ns_layout_path "$w/.nightshift" "$k")" = "$(NIGHTSHIFT_RUN=export-csv lib ns_layout_path "$w/.nightshift" "$k")" ] ||
      { echo "$k is not the parent's"; return 1; }
  done
  # Its worker's output stays in its own folder.
  [ "$(NIGHTSHIFT_RUN=$h lib ns_layout_path "$w/.nightshift" worker-output)" = "$hd/run/worker-output.log" ]
  [ -f "$hd/run/worker-output.log" ]
  [ ! -e "$hd/receipts" ] && [ ! -e "$hd/inbox" ] && [ ! -e "$hd/run/shift-log.md" ]
  # A receipt the helper writes lands in the parent's receipts folder, and the parent still works
  # its own item while the helper runs.
  one="$(NIGHTSHIFT_RUN=export-csv lib ns_item_rows "$punch" open | awk -F '\t' '$2 == "ab12" { print $1 }')"
  two="$(NIGHTSHIFT_RUN=export-csv lib ns_item_rows "$punch" open | awk -F '\t' '$2 == "cd34" { print $1 }')"
  rd="$(NIGHTSHIFT_RUN=export-csv lib ns_receipts_dir "$w")"
  r2="$(NIGHTSHIFT_RUN=export-csv lib ns_receipt_path "$w" "$two" cd34)"
  r1="$(NIGHTSHIFT_RUN=$h lib ns_receipt_path "$w" "$one" ab12)"
  [ "${r1%/*}" = "$rd" ]
  mkdir -p "$rd"
  printf '# two\n' >"$r2"
  touch -t 202601010000 "$r2"
  printf '# one\n' >"$r1"
  sleep 1
  [ "$(NIGHTSHIFT_RUN=$h lib ns_active_item "$w")" = "$one" ]
  [ "$(NIGHTSHIFT_RUN=export-csv lib ns_active_item "$w")" = "$two" ]
  # Once the helper's worker is gone, the item is the coordinator's to merge and close.
  stop_run_processes "$w" "$h"
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    [ "$(NIGHTSHIFT_RUN=export-csv lib ns_active_item "$w")" = "$one" ] && break
    sleep 0.3
  done
  [ "$(NIGHTSHIFT_RUN=export-csv lib ns_active_item "$w")" = "$one" ]
  # Archive of the helper files nothing; Archive of the parent files the helper's receipt with it.
  run env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN="$h" bash "$PLUGIN/runtime/archive-receipts.sh" --project "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -qF "nothing to file for $h"
  [ -f "$r1" ]
  sed -i.bak 's/^- \[ \] \*\*1\./- [x] **1./' "$punch"
  rm -f "$w/.nightshift/runs/export-csv/run/.shift-armed"
  printf 'shiftId=s1\n' >"$w/.nightshift/runs/export-csv/run/.ended"
  run env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv bash "$PLUGIN/runtime/archive-receipts.sh" --project "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  find "$w/.nightshift/archive" -name "${r1##*/}" | grep -q .
}

@test "a helper's worker leaves its output and how it ended in the helper's own folder" {
  w="$(helper_parent "helper ended")"
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/failing-agent" <<'SH'
#!/usr/bin/env bash
printf 'worked a bit\n'
for ((attempt = 0; attempt < 400; attempt++)); do
  if [ -f "$FAKE_AGENT_RELEASE" ]; then
    printf 'usage limit reached\n' >&2
    exit 3
  fi
  sleep 0.05
done
printf 'the test never released the helper\n' >&2
exit 1
SH
  chmod +x "$bin/failing-agent"
  FAKE_AGENT_RELEASE="$BATS_TEST_TMPDIR/release-agent"
  NIGHTSHIFT_WATCH_AGENT="$bin/failing-agent"
  NIGHTSHIFT_WORKER_SETTLE_SECONDS=0
  export FAKE_AGENT_RELEASE NIGHTSHIFT_WATCH_AGENT NIGHTSHIFT_WORKER_SETTLE_SECONDS
  run start_helper "$w" --item ab12
  : >"$FAKE_AGENT_RELEASE"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  hd="$(helper_home "$w" helper ab12)/run"
  for _ in $(seq 1 50); do grep -q '^ended=' "$hd/worker-result" 2>/dev/null && break; sleep 0.1; done
  grep -qx 'host=claude' "$hd/worker-result"
  grep -qx 'exit=3' "$hd/worker-result"
  grep -q '^ended=' "$hd/worker-result"
  ! grep -q '^signal=' "$hd/worker-result" || false
  grep -qx 'worked a bit' "$hd/worker-output.log"
  grep -qx 'usage limit reached' "$hd/worker-output.log"
  run env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID bash "$PLUGIN/runtime/status.sh" --project "$w" --run export-csv
  printf '%s\n' "$output" | grep -qF "$h, item ab12, not running, worker exit 3, log .nightshift/runs/export-csv/helpers/helper-ab12/run/worker-output.log, item still open" ||
    { echo "$output"; return 1; }
}

@test "a helper whose stand-in CLI exits 0 without a stop is ended" {
  w="$(helper_parent "helper exit 0")"
  FAKE_AGENT_RELEASE="$BATS_TEST_TMPDIR/release-exit-0"
  FAKE_AGENT_CODE=0
  NIGHTSHIFT_WATCH_AGENT="$(finish_agent)"
  NIGHTSHIFT_WORKER_SETTLE_SECONDS=0
  export FAKE_AGENT_RELEASE FAKE_AGENT_CODE NIGHTSHIFT_WATCH_AGENT NIGHTSHIFT_WORKER_SETTLE_SECONDS
  run start_helper "$w" --item ab12
  : >"$FAKE_AGENT_RELEASE"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  hd="$(helper_home "$w" helper ab12)/run"
  for _ in $(seq 1 50); do
    [ -f "$hd/.ended" ] && [ ! -L "$hd/.ended" ] && [ ! -e "$hd/.shift-armed" ] && break
    sleep 0.1
  done
  [ -f "$hd/.ended" ]
  [ ! -L "$hd/.ended" ]
  [ ! -e "$hd/.shift-armed" ]
  [ -f "$w/.nightshift/runs/export-csv/run/.shift-armed" ]
  [ ! -e "$w/.nightshift/runs/export-csv/run/.ended" ]
  stop_run_processes "$w" "$h"
}

@test "a Cursor helper that finishes headless books its session on its own item's receipt" {
  w="$(helper_parent "helper booked")"
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/agent" <<'SH'
#!/usr/bin/env bash
if [ "$1" = create-chat ]; then echo chat-77; exit 0; fi
printf '%s\n' '{"type":"system","subtype":"init","model":"composer-2"}'
printf '%s\n' '{"type":"result","usage":{"inputTokens":120,"outputTokens":34,"cacheReadTokens":500,"cacheWriteTokens":0,"reasoningTokens":12}}'
SH
  chmod +x "$bin/agent"
  run env -u NIGHTSHIFT_WATCH_AGENT PATH="$bin:$PATH" NIGHTSHIFT_WORKER_SETTLE_SECONDS=0 bash -c '
    cd "$1" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --host cursor --item ab12' _ "$w" "$START_HELPER" 3>&-
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  hd="$(helper_home "$w" helper ab12)/run"
  for _ in $(seq 1 100); do [ -f "$hd/.ended" ] && [ ! -e "$hd/.shift-armed" ] && break; sleep 0.1; done
  [ ! -e "$hd/.shift-armed" ]
  label="$(NIGHTSHIFT_RUN=export-csv lib ns_item_rows "$w/.nightshift/runs/export-csv/punch-list.md" open | awk -F '\t' '$2 == "ab12" { print $1 }')"
  receipt="$(NIGHTSHIFT_RUN=export-csv lib ns_receipt_path "$w" "$label" ab12)"
  row="$(sed -n '/^<!-- session-data$/,/^-->$/p' "$receipt" | grep " run=$h")" || { cat "$receipt"; return 1; }
  case "$row" in *' switched-away '*' host=cursor/composer-2 '*' turn=cursor:chat-77/input=120,'*) ;; *) echo "$row"; return 1 ;; esac
  grep -qF "| $label | open | helper · cursor · composer-2 | **input 120 · " "$w/.nightshift/runs/export-csv/receipts/README.md" ||
    { cat "$w/.nightshift/runs/export-csv/receipts/README.md"; return 1; }
}

@test "a helper whose stand-in CLI exits 1 is not ended" {
  w="$(helper_parent "helper exit 1")"
  FAKE_AGENT_RELEASE="$BATS_TEST_TMPDIR/release-exit-1"
  FAKE_AGENT_CODE=1
  NIGHTSHIFT_WATCH_AGENT="$(finish_agent)"
  NIGHTSHIFT_WORKER_SETTLE_SECONDS=0
  export FAKE_AGENT_RELEASE FAKE_AGENT_CODE NIGHTSHIFT_WATCH_AGENT NIGHTSHIFT_WORKER_SETTLE_SECONDS
  run start_helper "$w" --item ab12
  : >"$FAKE_AGENT_RELEASE"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  hd="$(helper_home "$w" helper ab12)/run"
  for _ in $(seq 1 50); do
    grep -qx 'exit=1' "$hd/worker-result" 2>/dev/null && break
    sleep 0.1
  done
  grep -qx 'exit=1' "$hd/worker-result"
  [ ! -e "$hd/.ended" ]
  [ -e "$hd/.shift-armed" ]
  stop_run_processes "$w" "$h"
}

@test "a helper can run on another host, which its record names and whose CLI it launches" {
  w="$(helper_parent "helper codex")"
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  printf '#!/usr/bin/env bash\nprintf "codex|%%s|%%s\\n" "$PWD" "$*" >>"$FAKE_AGENT_CALLS"\nsleep 30\n' >"$bin/codex"
  printf '#!/usr/bin/env bash\nif [ "$1" = create-chat ]; then echo chat-77; exit 0; fi\nprintf "agent|%%s|%%s\\n" "$PWD" "$*" >>"$FAKE_AGENT_CALLS"\nsleep 30\n' >"$bin/agent"
  chmod +x "$bin/codex" "$bin/agent"
  run env -u NIGHTSHIFT_WATCH_AGENT PATH="$bin:$PATH" bash -c '
    cd "$1" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --host codex --item ab12' _ "$w" "$START_HELPER" 3>&-
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  hwt="$(NIGHTSHIFT_RUN=$h lib ns_work_target "$w")"
  grep -qx 'host=codex' "$(helper_home "$w" helper ab12)/run/worker-result"
  for _ in $(seq 1 30); do [ -s "$FAKE_AGENT_CALLS" ] && break; sleep 0.1; done
  IFS='|' read -r cli where args <"$FAKE_AGENT_CALLS"
  [ "$cli" = codex ] && [ "$where" = "$hwt" ]
  case "$args" in "exec "*"Nightshift helper: you are run $h"*) ;; *) echo "$args"; return 1 ;; esac
  stop_run_processes "$w" "$h"
  # An independent parent gives Cursor its own helper branch and run records.
  w="$(helper_parent "helper cursor")"
  : >"$FAKE_AGENT_CALLS"
  run env -u NIGHTSHIFT_WATCH_AGENT PATH="$bin:$PATH" bash -c '
    cd "$1" && env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --host cursor --item ab12' _ "$w" "$START_HELPER" 3>&-
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  grep -qx 'host=cursor' "$(helper_home "$w" helper ab12)/run/worker-result"
  for _ in $(seq 1 30); do [ -s "$FAKE_AGENT_CALLS" ] && break; sleep 0.1; done
  IFS='|' read -r cli where args <"$FAKE_AGENT_CALLS"
  [ "$cli" = agent ]
  case "$args" in "--resume=chat-77 -p --workspace "*) ;; *) echo "$args"; return 1 ;; esac
  case "$args" in *" --output-format stream-json "*) ;; *) echo "$args"; return 1 ;; esac
  stop_run_processes "$w" "$h"
}

@test "a helper that cannot start reports the host's error and is cleared for a retry" {
  w="$(helper_parent "helper refused")"
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  printf '#!/usr/bin/env bash\nprintf "Workspace Trust Required\\n" >&2\nexit 1\n' >"$bin/refused-agent"
  chmod +x "$bin/refused-agent"
  NIGHTSHIFT_WATCH_AGENT="$bin/refused-agent"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 1 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -Fq 'Workspace Trust Required'
  printf '%s\n' "$output" | grep -F 'retry: ns start-helper --item ab12 --host claude --' ||
    { echo "$output"; return 1; }
  helper_gone "$w" helper ab12
  pwt="$(NIGHTSHIFT_RUN=export-csv lib ns_work_target "$w")"
  branch="$(git -C "$pwt" symbolic-ref --short HEAD)-helper-ab12"
  if git -C "$w/repo" show-ref --verify --quiet "refs/heads/$branch"; then
    echo "empty branch remains: $branch"
    return 1
  fi
  [ "$(git -C "$w/repo" worktree list --porcelain | grep -c '^worktree ')" -eq 2 ]
  [ -f "$w/.nightshift/runs/export-csv/run/.shift-armed" ]
}

@test "a helper CLI that refuses without an option starts once it is passed, and a launch with none adds nothing" {
  w="$(helper_parent "helper option")"
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/claude" <<'STUB'
#!/usr/bin/env bash
{
  printf -- '---\n'
  printf '%s\n' "$@"
} >>"$FAKE_AGENT_CALLS"
trusted=0
for arg in "$@"; do [ "$arg" = "--trust" ] && trusted=1; done
if [ "$trusted" -eq 0 ]; then
  printf 'Workspace Trust Required\nPass --trust if you trust this directory\n' >&2
  exit 1
fi
sleep 30
STUB
  chmod +x "$bin/claude"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  unset NIGHTSHIFT_WATCH_AGENT
  export PATH="$bin:$PATH"
  export NIGHTSHIFT_WORKER_SETTLE_SECONDS=1
  run start_helper "$w" --item ab12
  [ "$status" -eq 1 ] || { echo "$output"; return 1; }
  helper_gone "$w" helper ab12
  awk '
    /^---$/ { n++; c = 0; next }
    n == 1 { c++; line[c] = $0 }
    END {
      if (c < 2) exit 1
      if (line[c - 1] != "-p") exit 1
      for (i = 1; i <= c; i++) if (line[i] == "--trust") exit 1
    }
  ' "$FAKE_AGENT_CALLS"
  run start_helper "$w" --item ab12 -- --trust
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  awk '
    /^---$/ { n++; c = 0; next }
    n == 2 { c++; line[c] = $0 }
    END {
      if (c < 2) exit 1
      if (line[c - 1] != "--trust") exit 1
      if (index(line[c], "Nightshift helper:") != 1) exit 1
    }
  ' "$FAKE_AGENT_CALLS"
  stop_run_processes "$w" export-csv-helper-ab12
}

@test "a helper that commits before it exits at once keeps its branch" {
  w="$(helper_parent "helper committed")"
  bin="$BATS_TEST_TMPDIR/bin"
  mkdir -p "$bin"
  cat >"$bin/committing-agent" <<'SH'
#!/usr/bin/env bash
printf 'own\n' >own.txt
git add own.txt
git -c user.name=t -c user.email=t@example.com commit -q -m 'feat: own'
printf 'committed then exited\n'
exit 1
SH
  chmod +x "$bin/committing-agent"
  export NIGHTSHIFT_WATCH_AGENT="$bin/committing-agent"
  run start_helper "$w" --item ab12
  [ "$status" -eq 1 ] || { echo "$output"; return 1; }
  pwt="$(NIGHTSHIFT_RUN=export-csv lib ns_work_target "$w")"
  branch="$(git -C "$pwt" symbolic-ref --short HEAD)-helper-ab12"
  git -C "$w/repo" show-ref --verify --quiet "refs/heads/$branch"
  [ "$(git -C "$w/repo" rev-parse "$branch")" != "$(git -C "$pwt" rev-parse HEAD)" ]
  helper_gone "$w" helper ab12
  [ "$(git -C "$w/repo" worktree list --porcelain | grep -c '^worktree ')" -eq 2 ]
  printf '%s\n' "$output" | grep -F "its branch $branch has a commit of its own and was kept" ||
    { echo "$output"; return 1; }
}

@test "a reviewer starts read-only on the parent's commit and makes no commit" {
  w="$(helper_parent "helper review")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12 --review
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  r=export-csv-review-ab12
  printf '%s\n' "$output" | grep -qx "ok helper $r"
  rd="$(helper_home "$w" review ab12)"
  [ ! -e "$w/.nightshift/runs/$r" ]
  [ "$(sed -n 's/^parent=//p' "$rd/run/helper")" = export-csv ]
  [ "$(sed -n 's/^item=//p' "$rd/run/helper")" = ab12 ]
  [ "$(sed -n 's/^role=//p' "$rd/run/helper")" = review ]
  pwt="$(NIGHTSHIFT_RUN=export-csv lib ns_work_target "$w")"
  rwt="$(NIGHTSHIFT_RUN=$r lib ns_work_target "$w")"
  [ "$rwt" != "$pwt" ]
  base="$(git -C "$pwt" rev-parse HEAD)"
  [ "$(git -C "$rwt" rev-parse HEAD)" = "$base" ]
  [ "$(git -C "$rwt" symbolic-ref --short HEAD)" = "$(git -C "$pwt" symbolic-ref --short HEAD)-review-ab12" ]
  # Its findings go to the parent's snag log.
  [ "$(NIGHTSHIFT_RUN=$r lib ns_layout_path "$w/.nightshift" snag-log)" = "$(NIGHTSHIFT_RUN=export-csv lib ns_layout_path "$w/.nightshift" snag-log)" ]
  sleep 1
  stop_run_processes "$w" "$r"
  IFS='|' read -r where run_name _ <"$FAKE_AGENT_CALLS"
  [ "$where" = "$rwt" ] && [ "$run_name" = "$r" ]
  [ "$(git -C "$rwt" rev-parse HEAD)" = "$base" ]
  [ -z "$(git -C "$rwt" status --porcelain)" ]
  # A writing helper on the same item still starts beside it.
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  stop_run_processes "$w" export-csv-helper-ab12
}

@test "a stopped helper's worker records the signal that ended it" {
  w="$(helper_parent "helper signalled")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  sleep 1
  run lib ns_helper_stop "$w/.nightshift" "$h" "test over"
  [ "$output" = stopped ]
  hd="$(helper_home "$w" helper ab12)/run"
  for _ in $(seq 1 50); do grep -q '^ended=' "$hd/worker-result" 2>/dev/null && break; sleep 0.1; done
  grep -qx 'exit=143' "$hd/worker-result"
  grep -qx 'signal=TERM' "$hd/worker-result"
}

@test "a helper is let go at its first stop and closes only its own run" {
  w="$(helper_parent "helper stop")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  h=export-csv-helper-ab12
  sleep 1
  stop_run_processes "$w" "$h"
  policy="$(cat "$w/.nightshift/runs/export-csv/run/shift-policy.json")"
  run bash -c '. "$1"; NS="$2/.nightshift"; PROJECT_DIR="$2"; . "$3"; NIGHTSHIFT_RUN="$4" ns_gate_helper_done' \
    _ "$LIB" "$w" "$PLUGIN/hooks/shared/gate-core.sh" "$h"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  [ -f "$(helper_home "$w" helper ab12)/run/.ended" ]
  [ ! -e "$(helper_home "$w" helper ab12)/run/.shift-armed" ]
  # The parent's shift goes on exactly as it was.
  [ -f "$w/.nightshift/runs/export-csv/run/.shift-armed" ]
  [ ! -e "$w/.nightshift/runs/export-csv/run/.ended" ]
  [ "$(cat "$w/.nightshift/runs/export-csv/run/shift-policy.json")" = "$policy" ]
  grep -qF "helper $h clocked out" "$w/.nightshift/runs/export-csv/run/shift-log.md"
  # The parent itself is no helper.
  run bash -c '. "$1"; NS="$2/.nightshift"; PROJECT_DIR="$2"; . "$3"; NIGHTSHIFT_RUN=export-csv ns_gate_helper_done' \
    _ "$LIB" "$w" "$PLUGIN/hooks/shared/gate-core.sh"
  [ "$status" -eq 1 ]
}

@test "a parent with a stop-work order starts no helper" {
  w="$(helper_parent "helper refused")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  printf 'stopped by owner\n' >"$w/.nightshift/runs/export-csv/STOP"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q '^refuse stop '
  helper_gone "$w" helper ab12
  [ ! -e "$FAKE_AGENT_CALLS" ]
  [ "$(git -C "$w/repo" worktree list | wc -l | tr -d ' ')" = 2 ]
}

@test "a stop-work order written while a helper is launching leaves no helper running" {
  w="$(helper_parent "helper raced")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  # The order lands after the helper's record exists and before its worker starts: the helper's
  # worktree preparation writes it.
  stop="$w/.nightshift/runs/export-csv/STOP"
  f="$w/.nightshift/runs/export-csv/run/shift-policy.json"
  jq --arg p "printf 'stopped by owner\\n' >'$stop'" '.shift.prepare = $p' "$f" >"$f.new"
  mv "$f.new" "$f"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 1 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q '^refuse stop .*export-csv-helper-ab12 was starting'
  [ -f "$stop" ]
  [ -f "$(helper_home "$w" helper ab12)/STOP" ]
  # The worker its lease names was started and is gone.
  pid="$(sed -n 5p "$(helper_home "$w" helper ab12)/run/.shift-lease")"
  [ -n "$pid" ]
  for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$pid" 2>/dev/null || break; sleep 0.2; done
  ! kill -0 "$pid" 2>/dev/null || false
}

@test "a retry with another branch while the run's worker is live is refused and the worker's branch stays" {
  w="$(runs_site "branch-retry")"
  agent="$(fake_agent)"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls"
  run env NIGHTSHIFT_WATCH_AGENT="$agent" bash -c '
    cd "$1" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --plan "Dark mode" --host claude --background --branch first-branch' _ "$w" "$START_RUN" 3>&-
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  run env NIGHTSHIFT_WATCH_AGENT="$agent" bash -c '
    cd "$1" && env -u NIGHTSHIFT_RUN -u CLAUDE_CODE_SESSION_ID CLAUDE_PROJECT_DIR="$1" \
      bash "$2" --project "$1" --plan "Dark mode" --host claude --background --branch other-branch' _ "$w" "$START_RUN" 3>&-
  stop_run_processes "$w" dark-mode
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q '^refuse branch run dark-mode already works on first-branch (worker pid [0-9]*)'
  [ "$(cat "$w/.nightshift/runs/dark-mode/run/branch")" = first-branch ]
  [ "$(wc -l <"$FAKE_AGENT_CALLS" | tr -d ' ')" = 1 ]
}

@test "a staged plan the owner edits while Start runs stays staged, and the run keeps the revision it read" {
  w="$(runs_site "plan-edit")"
  plan="$w/.nightshift/staging/plans/dark-mode.md"
  # The worktree's prepare step runs after the plan is read and before it leaves staging: the
  # owner's save lands then.
  jq --arg cmd "printf '%s\n' '- [ ] **2. Added by the owner.**' >>'$plan'" '.shift.prepare = $cmd' \
    "$w/.nightshift/rules.json" >"$w/rules.tmp"
  mv "$w/rules.tmp" "$w/.nightshift/rules.json"
  run start_run "$w" "Dark mode"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q '^warn plan Dark mode changed while Start ran'
  grep -q 'Added by the owner' "$plan"
  ! grep -q 'Added by the owner' "$w/.nightshift/runs/dark-mode/punch-list.md" || false
}

# helper_record <workspace> — the helper's own record, so the worktree phase treats the run as a helper.
helper_record() {
  local hd
  hd="$(helper_home "$1" helper ab12)/run"
  mkdir -p "$hd"
  printf 'parent=export-csv\nitem=ab12\n' >"$hd/helper"
}

helper_phase() { # <workspace>
  env -u CLAUDE_CODE_SESSION_ID NIGHTSHIFT_RUN=export-csv-helper-ab12 \
    bash "$PREFLIGHT" --project "$1" --phase worktree
}

@test "a helper worktree already on its branch is reused, and the second run says so" {
  w="$(helper_parent "helper worktree again")"
  helper_record "$w"
  pwt="$(NIGHTSHIFT_RUN=export-csv lib ns_shift_worktree_field "$w" path)"
  branch="$(git -C "$pwt" symbolic-ref --short HEAD)-helper-ab12"
  hwt="${pwt}-ab12"
  git -C "$pwt" worktree add -q -b "$branch" "$hwt" HEAD
  run helper_phase "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'already done'
  printf '%s\n' "$output" | grep -F -q "$hwt"
  trees="$(git -C "$w/repo" worktree list | wc -l | tr -d ' ')"
  run helper_phase "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'already done'
  [ "$(git -C "$w/repo" worktree list | wc -l | tr -d ' ')" = "$trees" ]
  [ "$(git -C "$hwt" symbolic-ref --short HEAD)" = "$branch" ]
}

@test "a helper branch that already exists is kept, and the second run says so" {
  w="$(helper_parent "helper branch again")"
  helper_record "$w"
  pwt="$(NIGHTSHIFT_RUN=export-csv lib ns_shift_worktree_field "$w" path)"
  branch="$(git -C "$pwt" symbolic-ref --short HEAD)-helper-ab12"
  git -C "$pwt" branch "$branch" HEAD
  run helper_phase "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'already done'
  git -C "$w/repo" show-ref --verify --quiet "refs/heads/$branch"
  run helper_phase "$w"
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'already done'
}

@test "a helper path that is not the helper branch is still refused" {
  w="$(helper_parent "helper wrong path")"
  helper_record "$w"
  pwt="$(NIGHTSHIFT_RUN=export-csv lib ns_shift_worktree_field "$w" path)"
  mkdir -p "${pwt}-ab12"
  run helper_phase "$w"
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'refuse worktree'
}

@test "a helper that ended with no work is cleared, and one that left work resumes in place" {
  w="$(helper_parent "helper spent")"
  export FAKE_AGENT_CALLS="$BATS_TEST_TMPDIR/agent-calls-spent"
  NIGHTSHIFT_WATCH_AGENT="$(helper_agent)"
  export NIGHTSHIFT_WATCH_AGENT
  hd="$(helper_home "$w" helper ab12)"
  mkdir -p "$hd/run"
  printf 'parent=export-csv\nitem=ab12\n' >"$hd/run/helper"
  : >"$hd/run/.ended"
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'already done'
  run start_helper "$w" --item ab12
  [ "$status" -eq 1 ]
  printf '%s\n' "$output" | grep -q 'already exists'
  ! printf '%s\n' "$output" | grep -i -q 'remov' || { echo "$output"; return 1; }
  stop_run_processes "$w" export-csv-helper-ab12
  : >"$hd/run/.ended"
  rm -f "$hd/run/.shift-armed"
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'already done'
  hwt="$(NIGHTSHIFT_RUN=export-csv-helper-ab12 lib ns_work_target "$w")"
  branch="$(git -C "$hwt" symbolic-ref --short HEAD)"
  printf 'dirty\n' >"$hwt/dirty.txt"
  stop_run_processes "$w" export-csv-helper-ab12
  : >"$hd/run/.ended"
  rm -f "$hd/run/.shift-armed"
  prompts="$BATS_TEST_TMPDIR/resume-prompts"
  cat >"$BATS_TEST_TMPDIR/bin/resume-agent" <<SH
#!/usr/bin/env bash
printf '%s\n' "\$*" >>'$prompts'
sleep 30
SH
  chmod +x "$BATS_TEST_TMPDIR/bin/resume-agent"
  NIGHTSHIFT_WATCH_AGENT="$BATS_TEST_TMPDIR/bin/resume-agent"
  export NIGHTSHIFT_WATCH_AGENT
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'resumed export-csv-helper-ab12 in its worktree'
  ! printf '%s\n' "$output" | grep -i -q 'remov' || { echo "$output"; return 1; }
  [ "$(NIGHTSHIFT_RUN=export-csv-helper-ab12 lib ns_work_target "$w")" = "$hwt" ]
  [ "$(git -C "$hwt" symbolic-ref --short HEAD)" = "$branch" ]
  [ "$(cat "$hwt/dirty.txt")" = dirty ]
  git -C "$hwt" status --porcelain | grep -q 'dirty.txt'
  grep -q 'Continue from the work already in this worktree' "$prompts"
  stop_run_processes "$w" export-csv-helper-ab12
  git -C "$hwt" add dirty.txt
  git -C "$hwt" -c user.name=t -c user.email=t@example.com commit -q -m 'feat: left'
  committed="$(git -C "$hwt" rev-parse HEAD)"
  : >"$hd/run/.ended"
  rm -f "$hd/run/.shift-armed"
  : >"$prompts"
  run start_helper "$w" --item ab12
  [ "$status" -eq 0 ] || { echo "$output"; return 1; }
  printf '%s\n' "$output" | grep -q 'resumed export-csv-helper-ab12 in its worktree'
  ! printf '%s\n' "$output" | grep -i -q 'remov' || { echo "$output"; return 1; }
  [ "$(NIGHTSHIFT_RUN=export-csv-helper-ab12 lib ns_work_target "$w")" = "$hwt" ]
  [ "$(git -C "$hwt" rev-parse HEAD)" = "$committed" ]
  [ "$(git -C "$hwt" symbolic-ref --short HEAD)" = "$branch" ]
  grep -q 'Continue from the work already in this worktree' "$prompts"
  stop_run_processes "$w" export-csv-helper-ab12
}
