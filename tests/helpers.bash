# Shared helpers for the nightshift hook tests.
# Paths are relative to this file so suites under tests/<host>/ resolve the plugin too.
_TEST_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
HOOKS="$_TEST_ROOT/../plugins/nightshift/hooks"
RULES_TEMPLATE="$_TEST_ROOT/../plugins/nightshift/config/nightshift-rules-template.json"

# windows_module_source — the native Windows module as source text: its root and the parts it
# loads, in load order.
windows_module_source() {
  cat "$_TEST_ROOT/../plugins/nightshift/lib/Nightshift.psm1" \
    "$_TEST_ROOT"/../plugins/nightshift/lib/Nightshift.[0-9][0-9].ps1
}

# Create an isolated project with its own git repo and a .nightshift dir. Echoes the path.
# The suite must see only the env a test passes explicitly — a developer's own shell (or a
# host that feeds settings env into commands) must never leak NIGHTSHIFT_* into fixtures.
while IFS='=' read -r _v _; do
  case "$_v" in NIGHTSHIFT_*) unset "$_v" ;; esac
done < <(env)

# Suites that use many identical projects can seed one of each needed kind in setup_file.
seed_project_fixture() {
  local BATS_TEST_TMPDIR="$BATS_FILE_TMPDIR"
  _new_project "$1" ".project-$1" >/dev/null
}

_new_project() {
  local kind="$1" p="$BATS_TEST_TMPDIR/${2:-proj}"
  local fixture="${BATS_FILE_TMPDIR:-}/.project-$kind"
  if [ -n "${BATS_FILE_TMPDIR:-}" ] && [ -d "$fixture" ] && [ ! -e "$p" ]; then
    cp -R "$fixture" "$p" || return
  else
    mkdir -p "$p/.nightshift" || return
    cp "$RULES_TEMPLATE" "$p/.nightshift/rules.json" || return
    : >"$p/.nightshift/.shift-armed" || return
    git -C "$p" init -q || return
    git -C "$p" config user.email dev@example.com || return
    git -C "$p" config user.name tester || return
    # A developer's global signing config must not reach fixture commits made on a narrowed PATH.
    git -C "$p" config commit.gpgsign false || return
    git -C "$p" commit -q --allow-empty -m init || return
    if [ "$kind" = guarded ]; then guard_elevation "$p" || return; fi
  fi
  printf '%s' "$p"
}

new_project() { _new_project standard "$@"; }

# guard_elevation <workspace> — every elevation category set to deny, the owner who guards them.
# The shipped template allows them, so a test of the guard itself starts from here.
guard_elevation() {
  local f="$1/.nightshift/rules.json"
  jq '.elevation |= with_entries(.value.policy = "deny")' "$f" >"$f.new" || return
  mv "$f.new" "$f"
}

# new_guarded_project [name] — new_project with every elevation category denied. Echoes the path.
new_guarded_project() { _new_project guarded "$@"; }

# Create the recommended layout: a plain workspace folder that is NOT a repo, holding the code
# repo one level down and .nightshift beside it. Echoes the workspace path.
new_workspace() {
  local w="$BATS_TEST_TMPDIR/${1:-ws}"
  mkdir -p "$w/.nightshift"
  cp "$RULES_TEMPLATE" "$w/.nightshift/rules.json"
  : >"$w/.nightshift/.shift-armed"
  add_repo "$w" repo
  printf '%s' "$w"
}

# add_repo <workspace> <name> — add another git repo one level down.
add_repo() {
  local r="$1/$2"
  mkdir -p "$r"
  git -C "$r" init -q
  git -C "$r" config user.email dev@example.com
  git -C "$r" config user.name tester
  git -C "$r" config commit.gpgsign false
  git -C "$r" commit -q --allow-empty -m init
}

# Give <project>/.nightshift its own local receipts repo, as /nightshift:setup does.
receipts_init() {
  printf 'STOP\n.stall\n.notified\ndeadline\n.shift-session.tmp.*\n.shift-lease\n.shift-lease.tmp.*\n.lease-lock.d/\n' >"$1/.nightshift/.gitignore"
  git -C "$1/.nightshift" init -q
  git -C "$1/.nightshift" add -A
  git -C "$1/.nightshift" -c user.name=t -c user.email=t@example.com commit -q -m init
}

# A punch list with one open and one ticked box (TICKED=1, TOTAL=2).
# A background writer races the watchman it is meant to feed: on a loaded runner every sample can
# land before the subshell is even scheduled, so a live session reads as dead and the test fails
# with nothing wrong in the code. Writers signal once they are running; this blocks until then, so
# a red suite always means a real defect.
wait_writer() {
  local flag="$1" i=0
  while [ ! -e "$flag" ]; do
    i=$((i + 1))
    [ "$i" -lt 400 ] || { echo "background writer never started: $flag" >&2; return 1; }
    sleep 0.05
  done
}

punch_open() { printf '## Items\n- [ ] **1. first.**\n- [x] **2. done.**\n' >"$1/.nightshift/punch-list.md"; }
punch_done() { printf '## Items\n- [x] **1. first.**\n- [x] **2. done.**\n' >"$1/.nightshift/punch-list.md"; }

# arm_snapshot <project> — record the contract and items digests of the current punch list in the
# shift policy, and the list itself for the clock-out gate's history, as arming records them.
arm_snapshot() {
  local lib="$_TEST_ROOT/../plugins/nightshift/lib/lib.sh" list="$1/.nightshift/punch-list.md"
  bash -c '. "$1"; ns_punch_list_note "$2" "$3"' _ "$lib" "$1/.nightshift" "$list" || :
  jq -nc --arg c "$(bash -c '. "$1"; ns_punch_contract_digest "$2"' _ "$lib" "$list")" \
    --arg i "$(bash -c '. "$1"; ns_punch_items_digest "$2"' _ "$lib" "$list")" \
    '{schemaVersion:1,shiftId:"9f2c40ab77e51d63",createdAt:"2026-09-02T02:30:00Z",source:"composition",verificationLevel:"final",toolingPolicy:"existing-tools",contractDigest:$c,itemsDigest:$i}' \
    >"$1/.nightshift/shift-policy.json"
}

# hook_payload <json> command... — deliver a fixture after jq has finished.
# Idle and cold-stop exit before reading stdin. A live `jq | hook` pipe then
# makes GNU jq write "Broken pipe" on stderr, which bats treats as output.
hook_payload() {
  local json="$1"
  shift
  "$@" <<<"$json"
}

# bind_session <project> [sid] [host] — record the shift's conversation in an armed site that names
# none, as Start's binding probe does. A site already bound, or not armed, is left as it is.
bind_session() {
  bash -c '. "$1" || exit 1
    root="$(ns_workspace_root "$2" 2>/dev/null)" || exit 0
    ns="$root/.nightshift"
    [ -f "$(ns_layout_path "$ns" armed)" ] || exit 0
    ns_session_present "$ns" || ns_session_claim "$ns" "$3" "" "" "" "$4" || :' \
    nightshift "$_TEST_ROOT/../plugins/nightshift/lib/lib.sh" "$1" "${2:-test-shift-session}" "${3:-claude}"
}

# two_runs [name] — a version-3 workspace with two armed runs, `a` and `b`, each with one open item
# and its own bound conversation (`sid-a`, `sid-b`), as two Starts leave it. Echoes the workspace.
two_runs() {
  local p r
  p="$(new_project "${1:-two-runs}")"
  rm -f "$p/.nightshift/.shift-armed"
  printf '3\n' >"$p/.nightshift/state-version"
  for r in a b; do
    mkdir -p "$p/.nightshift/runs/$r/run"
    printf '# Punch List — %s\n\n## Items\n- [ ] **1. %s first.**\n' "$r" "$r" >"$p/.nightshift/runs/$r/punch-list.md"
    : >"$p/.nightshift/runs/$r/run/.shift-armed"
    NIGHTSHIFT_RUN="$r" bash -c '. "$1"; ns_session_claim "$2" "$3" "" "" "" claude' \
      _ "$_TEST_ROOT/../plugins/nightshift/lib/lib.sh" "$p/.nightshift" "sid-$r"
  done
  printf '%s' "$p"
}

# helper_run <project> <parent> <item> <pid> — a helper run of <parent> working <item>: its record,
# its armed marker, a lease naming <pid> as its worker, and a worktree record pointing at a folder
# that holds the helper's uncommitted work.wip. Echoes the helper's name.
helper_run() {
  local h="$2-helper-$3" d
  d="$1/.nightshift/runs/$h"
  mkdir -p "$d/run" "$1/helper-worktree"
  printf 'parent=%s\nitem=%s\n' "$2" "$3" >"$d/run/helper"
  : >"$d/run/.shift-armed"
  printf '\nclaude\n1\nnonce1\n%s\n\n' "$4" >"$d/run/.shift-lease"
  printf 'half done\n' >"$1/helper-worktree/work.wip"
  printf 'path=%s\nbranch=shift/x-helper-%s\n' "$1/helper-worktree" "$3" >"$d/run/shift-worktree"
  printf '%s' "$h"
}

# worker_lease <project> <run> <pid> — a lease naming <pid> as the run's worker.
worker_lease() {
  printf '\nclaude\n1\nnonce1\n%s\n\n' "$3" >"$1/.nightshift/runs/$2/run/.shift-lease"
}

# runs_site [name] — a version-3 workspace with no run yet, its code repo beside it holding a commit
# and the owner's uncommitted work, and two plans waiting in staging: "Export CSV" and "Dark mode".
# The name may hold spaces. Echoes the workspace.
runs_site() {
  local w n k
  w="$BATS_TEST_TMPDIR/${1:-runs site}"
  mkdir -p "$w/.nightshift/run" "$w/.nightshift/runs" "$w/.nightshift/staging/plans"
  cp "$RULES_TEMPLATE" "$w/.nightshift/rules.json"
  printf '3\n' >"$w/.nightshift/state-version"
  add_repo "$w" repo
  printf 'app\n' >"$w/repo/app.txt"
  git -C "$w/repo" add app.txt
  git -C "$w/repo" commit -q -m app
  printf 'owner work in progress\n' >>"$w/repo/app.txt"
  printf 'notes\n' >"$w/repo/notes.txt"
  printf '%s\n' "$(cd -P "$w/repo" && pwd)" >"$w/.nightshift/run/work-target"
  printf 'repository\n' >"$w/.nightshift/run/work-mode"
  for n in "Export CSV" "Dark mode"; do
    k="$(printf '%s' "$n" | tr 'A-Z ' 'a-z-')"
    printf '# Punch List — %s\n\n## Contract\n\n- Work in the run.\n\n## Gates\n\n## Items\n\n- [ ] **1. Do %s.**\n  - Verify: true\n  - Commit: `feat: x`\n' \
      "$n" "$n" >"$w/.nightshift/staging/plans/$k.md"
  done
  printf '%s' "$(cd -P "$w" && pwd)"
}

# owner_state <repo> — HEAD, branch, index, tracked edits and untracked files of the owner's checkout.
owner_state() {
  git -C "$1" rev-parse HEAD
  git -C "$1" symbolic-ref -q HEAD
  git -C "$1" status --porcelain
  git -C "$1" diff
  git -C "$1" diff --cached
  cat "$1/app.txt" "$1/notes.txt"
}

# gate_sid <project> <session-id> [ENV=VAL ...] — a Stop from one named conversation.
gate_sid() {
  local p="$1" sid="$2"
  shift 2
  hook_payload "$(jq -nc --arg sid "$sid" '{hook_event_name:"Stop",session_id:$sid,transcript_path:""}')" \
    env "$@" CLAUDE_PROJECT_DIR="$p" bash "$HOOKS/run.sh" claude clock-out-gate
}

# gate <project> [ENV=VAL ...] — a Stop from the shift's own conversation; the gate reads stdin now.
gate() {
  local p="$1"
  shift
  bind_session "$p"
  hook_payload "$(jq -nc '{hook_event_name:"Stop",session_id:"test-shift-session",transcript_path:""}')" \
    env "$@" CLAUDE_PROJECT_DIR="$p" bash "$HOOKS/run.sh" claude clock-out-gate
}

# hardhat_bash <project> <command> [ENV=VAL ...]
hardhat_bash() {
  local p="$1" c="$2"
  shift 2
  hook_payload "$(jq -nc --arg c "$c" '{tool_name:"Bash",tool_input:{command:$c}}')" \
    env "$@" CLAUDE_PROJECT_DIR="$p" bash "$HOOKS/run.sh" claude hardhat
}

# hardhat_sid_bash <project> <session-id> <command> [ENV=VAL ...]
hardhat_sid_bash() {
  local p="$1" sid="$2" c="$3"
  shift 3
  hook_payload "$(jq -nc --arg sid "$sid" --arg c "$c" \
    '{tool_name:"Bash",session_id:$sid,tool_input:{command:$c}}')" \
    env "$@" CLAUDE_PROJECT_DIR="$p" bash "$HOOKS/run.sh" claude hardhat
}

# hardhat_bash_cwd <project> <cwd> <command> [ENV=VAL ...]
hardhat_bash_cwd() {
  local p="$1" w="$2" c="$3"
  shift 3
  hook_payload "$(jq -nc --arg c "$c" --arg w "$w" '{tool_name:"Bash",cwd:$w,tool_input:{command:$c}}')" \
    env "$@" CLAUDE_PROJECT_DIR="$p" bash "$HOOKS/run.sh" claude hardhat
}

# hardhat_ask <project> [ENV=VAL ...]
hardhat_ask() {
  local p="$1"
  shift
  hook_payload "$(jq -nc '{tool_name:"AskUserQuestion",tool_input:{}}')" \
    env "$@" CLAUDE_PROJECT_DIR="$p" bash "$HOOKS/run.sh" claude hardhat
}

# ---------------------------------------------------------------------------------------------
# Shift-ownership fixtures. The conversation record and the process lease are line-oriented
# files the runtime reads by position, so a test that plants one states every line. These write
# the file directly — a fixture must be able to describe states the write helpers refuse.

# session_record <project> <sid> <transcript> <pid> <start> <host>
session_record() {
  local f="$1/.nightshift/.shift-session"
  printf '%s\n%s\n%s\n%s\n%s\n' "$2" "$3" "$4" "$5" "$6" >"$f"
  chmod 600 "$f"
}

# lease_record <project> <sid> <host> <generation> <nonce> <pid> <start>
lease_record() {
  local f="$1/.nightshift/.shift-lease"
  printf '%s\n%s\n%s\n%s\n%s\n%s\n' "$2" "$3" "$4" "$5" "$6" "$7" >"$f"
  chmod 600 "$f"
}

# cursor_worker_ran <project> <worker> — a CLI worker a revival is running: the worker record
# and the recovery lease that revival took for this process, which is still alive.
cursor_worker_ran() {
  local start
  printf '%s\n' "$2" >"$1/.nightshift/.shift-worker"
  start="$(ps -o lstart= -p $$ 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//')"
  lease_record "$1" origin-ide cursor 2 cursor.2.1.1.1 "$$" "$start"
}

# cursor_worker_moved <project> <worker> — a CLI worker that ticked a box and exited. The
# recovery lease names a dead process. One open box is kept so the shift is not done.
cursor_worker_moved() {
  local punch="$1/.nightshift/punch-list.md"
  if ! grep -qE '^- \[[xX]\]' "$punch" 2>/dev/null; then
    printf -- '- [x] **0. moved.**\n' >>"$punch"
  fi
  printf '%s\n' "$2" >"$1/.nightshift/.shift-worker"
  lease_record "$1" origin-ide cursor 2 cursor.2.1.1.1 "$(reaped_pid)" ""
}

lease_scope()      { sed -n 1p "$1/.nightshift/.shift-lease"; }
lease_generation() { sed -n 3p "$1/.nightshift/.shift-lease"; }
lease_nonce()      { sed -n 4p "$1/.nightshift/.shift-lease"; }
lease_holder_pid() { sed -n 5p "$1/.nightshift/.shift-lease"; }

# process_start <pid> — the start-time line the runtime pairs with a pid, in its own format.
process_start() {
  ps -o lstart= -p "$1" 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//'
}

# reaped_pid — a pid whose process has exited and been waited for: provably dead.
reaped_pid() {
  local pid
  bash -c ':' &
  pid=$!
  wait "$pid" 2>/dev/null || true
  printf '%s' "$pid"
}

# reclaim_log_count <project> [old-generation new-generation]
# How many times the shift log records a lease reclaim: any reclaim with no generations given,
# or the exact sentence for that one transition when both are.
reclaim_log_count() {
  local log="$1/.nightshift/shift-log.md"
  local needle='lease reclaimed by the recorded conversation after a dead recovery attempt'
  [ -f "$log" ] || { printf '0'; return 0; }
  if [ "$#" -eq 3 ]; then needle="$needle (generation $2 → $3)"; fi
  grep -cF "$needle" "$log" || true
}

is_block() { printf '%s' "$1" | grep -q '"decision":"block"' && printf '%s' "$1" | jq -e . >/dev/null; }
is_deny() { printf '%s' "$1" | grep -q '"permissionDecision":"deny"' && printf '%s' "$1" | jq -e . >/dev/null; }

# Letting something through is a positive claim, not the absence of a string: the hook must have
# run to completion AND said nothing. `! is_deny "$output"` alone also passes when the hook
# crashed, was never invoked, or exited before reaching the rule under test — which is no
# assertion at all. These read bats' own $status/$output, so call them with no arguments.
is_allow() { [ "$status" -eq 0 ] && [ -z "$output" ]; }
is_release() { [ "$status" -eq 0 ] && [ -z "$output" ]; }

# ---------------------------------------------------------------------------------------------
# Engine-parity helpers, shared by any suite comparing a native (bash/PowerShell) reimplementation
# against the Python reference: building a controlled, minimal PATH of symlinks to real tools so
# a script can be run against an exact, known toolset (with or without jq/python3) and compared
# byte-for-byte across engines. A test file that uses these sets its own `PWSH_BIN` (empty when no
# pwsh binary exists on the real PATH) before relying on `have_pwsh`.

have_pwsh() { [ -n "$PWSH_BIN" ]; }

# controlled_bin <dir-name> — makes and echoes an empty $BATS_TEST_TMPDIR/<dir-name> for a
# test to drop fake executables into.
controlled_bin() {
  local d="$BATS_TEST_TMPDIR/$1"
  mkdir -p "$d"
  printf '%s' "$d"
}

# fake_exe <dir> <name> <script-line...> — writes an executable POSIX shell script.
fake_exe() {
  local dir="$1" name="$2"
  shift 2
  {
    printf '#!/bin/sh\n'
    printf '%s\n' "$@"
  } >"$dir/$name"
  chmod +x "$dir/$name"
}

# resolve_tool_path <tool> — prints an absolute path for <tool>. Bypasses any shell function
# or alias of the same name in the calling shell (a wrapped `grep`/`find`, say) so it can never
# leak into a fixture's controlled PATH, and falls back to /bin or /usr/bin for builtins like
# `test`, `printf`, `true`, `false` that `command -v` reports by bare name only.
resolve_tool_path() {
  local tool="$1" real cand
  real="$(unset -f "$tool" 2>/dev/null; command -v "$tool" 2>/dev/null)"
  case "$real" in
  */*)
    printf '%s' "$real"
    return 0
    ;;
  esac
  for cand in "/bin/$tool" "/usr/bin/$tool"; do
    if [ -x "$cand" ]; then
      printf '%s' "$cand"
      return 0
    fi
  done
  return 1
}

# build_toolset_bin <dir-name> <tool...> — makes $BATS_TEST_TMPDIR/<dir-name> containing a
# symlink to each named tool's real, resolved location. Echoes the dir path.
build_toolset_bin() {
  local d tool real
  d="$BATS_TEST_TMPDIR/$1"
  shift
  mkdir -p "$d"
  for tool in "$@"; do
    real="$(resolve_tool_path "$tool")" || { echo "test host is missing required tool: $tool" >&2; return 1; }
    ln -s "$real" "$d/$tool"
  done
  printf '%s' "$d"
}

# share_through_git <workspace> — what Setup writes when the team shares through Git: the shipped
# .nightshift/.gitignore and .gitattributes.
share_through_git() {
  bash "$_TEST_ROOT/../plugins/nightshift/runtime/scaffold.sh" --project "$1" shared >/dev/null
}
