#!/usr/bin/env bash
# start-run.sh — start a named plan as a run of its own.
#
#   start-run.sh --project DIR --plan NAME --host claude|codex|cursor [--background] [--settings NAME]
#                [--branch NAME] [--model NAME] [--effort LEVEL] [-- CLI-arg...]
#
# --branch names the branch the run works on: the checkout's current one, an existing work branch,
# or a new one made from the remote's default branch. Without it the run gets a branch of its own.
# Git refuses a branch another worktree holds.
#
# A started run is written to the plan's record with the runner's Git user name.
#
# --settings selects a member's settings file, settings/<NAME>.json, for this run alone: its values
# are laid over the team's rules.json, beneath the run's own rules file, and reach every helper the
# run starts.
#
# In a workspace that keeps runs, a plan waiting in staging/plans/ becomes a run. Its folder under
# runs/ is claimed first, named by runs.layout from the plan's title; the plan's punch list is
# written into it with the run's own paths; in repository mode the run is set to work in a git
# worktree of its own (a run rules file holding shift.isolation, unless the run already has one),
# and the Start preflight, snapshot and worktree phases run for it. Only when every step has
# succeeded does the plan leave staging, so a failed step leaves the plan staged and the owner's
# checkout and index as they were, and running this again finishes the run instead of making a
# second one. On a site that shares its plans through Git the plan stays staged as the team's record
# and the run works from its own copy; a teammate's run of the same plan, pulled through Git, is
# never taken over.
#
# Without --background, Start continues in the conversation that asked, with NIGHTSHIFT_RUN set to
# the run printed here. With --background, this arms the run, takes its lease for a headless worker
# started the way the watchman starts a fresh one, and starts the run's watchman; the conversation
# that asked stays free. A run whose lease names a live worker is never started twice.
#
# --model and --effort, with --background, are the common spelling. Each host puts them on its own
# command line. Anything after -- is passed to that background worker's CLI as written, just before
# its prompt, and wins over that spelling. With nothing after -- and neither flag, the command is
# unchanged. A worker that exits at once is reported with the
# CLI's own message and the command to retry with.
#
# Prints one verdict per line, as the Start preflight does: `ok run <name>` names the run, then
# `ok`, `warn` or `refuse` lines for each step, each refusal followed by its `repair`.
# Exit: 0 placed (and started, with --background) · 1 refused · 2 usage
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
_here="$(cd -P "$_here" && pwd)" || exit 2
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-${CURSOR_PROJECT_DIR:-$PWD}}}"
PLAN=""
BACKGROUND=0
HOST_NAME=""
SETTINGS=""
BRANCH_ARG=""
MODEL=""
EFFORT=""
EXTRA=()
while [ $# -gt 0 ]; do
  case "$1" in
    --model)
      [ $# -ge 2 ] || { printf 'start-run: --model needs a value\n' >&2; exit 2; }
      MODEL="$2"
      shift 2
      ;;
    --effort)
      [ $# -ge 2 ] || { printf 'start-run: --effort needs a value\n' >&2; exit 2; }
      EFFORT="$2"
      shift 2
      ;;
    --project)
      [ $# -ge 2 ] || { printf 'start-run: --project needs a value\n' >&2; exit 2; }
      PROJECT="$2"
      shift 2
      ;;
    --plan)
      [ $# -ge 2 ] || { printf 'start-run: --plan needs a value\n' >&2; exit 2; }
      PLAN="$2"
      shift 2
      ;;
    --host)
      [ $# -ge 2 ] || { printf 'start-run: --host needs a value\n' >&2; exit 2; }
      HOST_NAME="$2"
      shift 2
      ;;
    --background)
      BACKGROUND=1
      shift
      ;;
    --settings)
      [ $# -ge 2 ] || { printf 'start-run: --settings needs a value\n' >&2; exit 2; }
      SETTINGS="$2"
      shift 2
      ;;
    --branch)
      [ $# -ge 2 ] || { printf 'start-run: --branch needs a value\n' >&2; exit 2; }
      BRANCH_ARG="$2"
      shift 2
      ;;
    --)
      shift
      if [ $# -gt 0 ]; then EXTRA=("$@"); fi
      break
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 2
      ;;
    *) printf 'start-run: unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done
PLAN="$(printf '%s' "$PLAN" | tr -d '\r\n')"
[ -n "${PLAN//[[:space:]]/}" ] || { printf 'start-run: --plan is required\n' >&2; exit 2; }
ns_host_known "$HOST_NAME" || { printf 'start-run: --host must name a host in hosts/: %s\n' "$(ns_host_names | tr '\n' ' ')" >&2; exit 2; }
if [ -n "$MODEL" ] || [ -n "$EFFORT" ]; then
  if [ ${#EXTRA[@]} -gt 0 ]; then
    ns_worker_launch_choice "$HOST_NAME" "$MODEL" "$EFFORT" "${EXTRA[@]}" || {
      printf 'refuse worker %s\n' "$NS_WORKER_ERR"
      printf 'repair change the model or the effort, then run this again\n'
      exit 1
    }
  else
    ns_worker_launch_choice "$HOST_NAME" "$MODEL" "$EFFORT" || {
      printf 'refuse worker %s\n' "$NS_WORKER_ERR"
      printf 'repair change the model or the effort, then run this again\n'
      exit 1
    }
  fi
fi

ok() { printf 'ok %s\n' "$1"; }
warn() { printf 'warn %s\n' "$1"; }
refuse() {
  printf 'refuse %s\n' "$1"
  [ -z "${2:-}" ] || printf 'repair %s\n' "$2"
  exit 1
}

# phase <name> — one Start preflight phase for this run, its verdicts relayed; status 1 on refusal.
phase() {
  local out rc
  if [ "$1" = preflight ]; then
    out="$(bash "$_here/start-preflight.sh" --project "$WORKSPACE" --host "$HOST_NAME" 2>&1)"
  else
    out="$(bash "$_here/start-preflight.sh" --project "$WORKSPACE" --phase "$1" 2>&1)"
  fi
  rc=$?
  PHASE_OUT="$out"
  printf '%s\n' "$out" | grep -E '^(warn|refuse|explain|repair) ' || :
  [ "$1" != worktree ] || printf '%s\n' "$out" | grep -E '^ok worktree ' || :
  return "$rc"
}

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || refuse "workspace no workspace at $PROJECT" "run Setup in the project first"
NS="$WORKSPACE/.nightshift"
[ -d "$NS" ] && [ ! -L "$NS" ] || refuse "workspace no .nightshift/ at $WORKSPACE" "run Setup in the project first"
ns_layout_per_run "$NS" punch-list ||
  refuse "layout this workspace keeps one shift at a time" "preview the move to run folders with ns migrate-state, make it with --apply, then run this again"

# A member's settings are checked before anything is placed, so a refused file leaves no run behind.
if [ -n "$SETTINGS" ]; then
  PROBLEMS="$(ns_member_settings_problems "$WORKSPACE" "$SETTINGS")"
  if [ -n "$PROBLEMS" ]; then
    printf 'refuse settings %s cannot be selected for this run\n' "$SETTINGS"
    printf '%s\n' "$PROBLEMS" | sed 's/^/explain /'
    printf 'repair fix the file, then run this again\n'
    exit 1
  fi
fi

# ---------------------------------------------------------------- the run's branch
WANT_BRANCH="$BRANCH_ARG"
if [ -n "$WANT_BRANCH" ]; then
  git check-ref-format --branch "$WANT_BRANCH" >/dev/null 2>&1 ||
    refuse "branch $WANT_BRANCH is not a branch name" "pass a branch name Git accepts"
fi

KEY="$(ns_receipt_slug "$PLAN")"
[ -n "$KEY" ] || refuse "plan $PLAN has no letters or digits to name it by"
PLAN_FILE="$(ns_layout_path "$NS" plans)/$KEY.md"
STAGED=0
if [ -f "$PLAN_FILE" ] && [ ! -L "$PLAN_FILE" ]; then STAGED=1; fi

# ---------------------------------------------------------------- the run
# The run a plan already went into in this clone is reused: its punch list carries the plan's title.
# Otherwise the folder is claimed now, before anything is written, so a second start of the same plan
# finds it.
SHARED_RECEIPTS=0
! ns_site_shares "$WORKSPACE" receipts || SHARED_RECEIPTS=1
RUN=""
while IFS= read -r r; do
  [ -n "$r" ] || continue
  run_rel="$(ns_layout_run_dir "$NS" "$r")" || continue
  f="$NS/$run_rel/punch-list.md"
  [ -f "$f" ] && [ ! -L "$f" ] || continue
  [ "$SHARED_RECEIPTS" -eq 0 ] || ns_run_is_local "$NS" "$r" || continue
  if [ "$(ns_receipt_slug "$(ns_shift_name "$f")")" = "$KEY" ]; then
    RUN="$r"
    break
  fi
done <<RUNS
$(ns_layout_runs "$NS")
RUNS
if [ -z "$RUN" ]; then
  [ "$STAGED" -eq 1 ] ||
    refuse "plan no plan named $PLAN in $(ns_layout_name "$NS" plans)" "list the waiting plans with ns plan-enter, or open the plan room to write one"
  DIR="$(ns_run_dir "$WORKSPACE" "$(date +%Y-%m-%d)" unknown "$(ns_shift_name "$PLAN_FILE")")" ||
    refuse "run could not claim a run folder under $NS/runs" "check that .nightshift/ is writable, then run this again"
  [ -d "$DIR" ] && [ ! -L "$DIR" ] || refuse "run $DIR is not a plain folder" "move it aside, then run this again"
  RUN="${DIR##*/}"
fi
export NIGHTSHIFT_RUN="$RUN"
ok "run $RUN"

# A run already worked by a live process is not started twice, and the records that worker reads are
# not rewritten under it: a branch other than the one it works on is refused before anything is
# written, and a background start leaves the run as it is.
LIVE_PID=""
if ns_lease_valid "$NS" && [ -n "${NS_LEASE_PID:-}" ] &&
  ns_recorded_process "$NS_LEASE_PID" "${NS_LEASE_START:-}"; then
  LIVE_PID="$NS_LEASE_PID"
fi
RUN_BRANCH_FILE="$(ns_layout_path "$NS" run-branch)"
if [ -n "$LIVE_PID" ] && [ -n "$WANT_BRANCH" ]; then
  RECORDED_BRANCH=""
  if [ -f "$RUN_BRANCH_FILE" ]; then IFS= read -r RECORDED_BRANCH <"$RUN_BRANCH_FILE" || RECORDED_BRANCH=""; fi
  [ "$RECORDED_BRANCH" = "$WANT_BRANCH" ] ||
    refuse "branch run $RUN already works on ${RECORDED_BRANCH:-the current checkout branch} (worker pid $LIVE_PID)" "start it again without --branch, or stop that worker first"
fi
if [ "$BACKGROUND" -eq 1 ] && [ -n "$LIVE_PID" ]; then
  ok "worker already running for $RUN (pid $LIVE_PID)"
  exit 0
fi

# The branch this run works on, kept with the run's own runtime files; the worktree step reads it.
if [ -n "$WANT_BRANCH" ]; then
  if ! mkdir -p "${RUN_BRANCH_FILE%/*}" || ! printf '%s\n' "$WANT_BRANCH" >"$RUN_BRANCH_FILE"; then
    refuse "branch could not write $RUN_BRANCH_FILE" "check that .nightshift/ is writable, then run this again"
  fi
  ok "branch $WANT_BRANCH"
fi

# The member settings this run uses, kept with the run's own runtime files: the choice is the
# runner's, and every helper of the run reads it from there.
SELECTED=""
SELECTION="$(ns_layout_path "$NS" member-settings)"
if [ -f "$SELECTION" ]; then IFS= read -r SELECTED <"$SELECTION" || SELECTED=""; fi
if [ -n "$SETTINGS" ]; then
  [ -z "$SELECTED" ] || [ "$SELECTED" = "$SETTINGS" ] ||
    refuse "settings run $RUN already uses settings/$SELECTED.json" "start it again without --settings, or file that run with Archive first"
  if [ -z "$SELECTED" ]; then
    if ! mkdir -p "${SELECTION%/*}" || ! printf '%s\n' "$SETTINGS" >"$SELECTION"; then
      refuse "settings could not write $SELECTION" "check that .nightshift/ is writable, then run this again"
    fi
  fi
  SELECTED="$SETTINGS"
fi
if [ -n "$SELECTED" ]; then
  ok "settings settings/$SELECTED.json over the team's rules.json, for this run"
fi

# ---------------------------------------------------------------- the punch list
# The run works from one revision of a staged plan, read once here. An edit the owner saves while
# Start runs is not taken out of staging with it.
PLAN_SNAP=""
if [ "$STAGED" -eq 1 ]; then
  if ! PLAN_SNAP="$(mktemp "${TMPDIR:-/tmp}/ns-plan.XXXXXX")" || ! cp "$PLAN_FILE" "$PLAN_SNAP"; then
    refuse "plan could not read $PLAN_FILE" "check that the plan is readable, then run this again"
  fi
  trap 'rm -f "$PLAN_SNAP"' EXIT
fi
PUNCH="$(ns_layout_path "$NS" punch-list)"
if [ -e "$PUNCH" ] || [ -L "$PUNCH" ]; then
  [ -f "$PUNCH" ] && [ ! -L "$PUNCH" ] && [ "$(ns_receipt_slug "$(ns_shift_name "$PUNCH")")" = "$KEY" ] ||
    refuse "run $RUN already holds another punch list" "pick another plan name, or file that run with Archive first"
  ok "punch-list $(ns_layout_name "$NS" punch-list) holds the plan"
else
  TMP="$PUNCH.tmp.$$"
  # A run the team shares names its paths from the workspace root, so its punch list reads the same
  # in every clone and carries no runner's own folders into Git.
  TEMPLATE_WS="$WORKSPACE"
  [ "$SHARED_RECEIPTS" -eq 0 ] || TEMPLATE_WS=.
  run_rel="$(ns_layout_run_dir "$NS" "$RUN")" || run_rel="runs/$RUN"
  if ! ns_owner_template "${PLAN_SNAP:-$PLAN_FILE}" "$TEMPLATE_WS" "$TEMPLATE_WS/.nightshift/$run_rel" >"$TMP" 2>/dev/null || ! mv -f "$TMP" "$PUNCH"; then
    rm -f "$TMP"
    refuse "punch-list could not write $(ns_layout_name "$NS" punch-list)" "check that .nightshift/ is writable, then run this again"
  fi
  ok "punch-list the plan is written to $(ns_layout_name "$NS" punch-list)"
fi
SCAFFOLD_OUT="$(bash "$_here/scaffold.sh" --project "$WORKSPACE" 2>&1)" ||
  refuse "scaffold $(printf '%s' "$SCAFFOLD_OUT" | tail -n 1)" "check that .nightshift/ is writable, then run this again"

# ---------------------------------------------------------------- the run's worktree
# Runs share the owner's checkout only through git: each one that writes code works in a worktree
# of its own. The run's own rules file says so, where the owner can read and change it.
if [ "$(ns_work_mode "$WORKSPACE" 2>/dev/null)" != artifact ]; then
  ns_layout_rel_at RULES_REL "$NS_LAYOUT_VERSION" rules ||
    refuse "rules this layout names no rules file" "run ns doctor, then run this again"
  run_rel="$(ns_layout_run_dir "$NS" "$RUN")" || run_rel="runs/$RUN"
  RUN_RULES="$NS/$run_rel/$RULES_REL"
  if [ ! -e "$RUN_RULES" ] && [ ! -L "$RUN_RULES" ]; then
    printf '{\n  "shift": {\n    "isolation": "worktree"\n  }\n}\n' >"$RUN_RULES" ||
      refuse "rules could not write $RUN_RULES" "check that .nightshift/ is writable, then run this again"
  fi
fi
phase preflight || refuse "preflight the run was not started" "fix what the preflight named, then run this again"
if [ "$BACKGROUND" -eq 1 ] && printf '%s\n' "$PHASE_OUT" | grep -q '^warn permissions '; then
  warn "permissions in the background nobody can answer a prompt: the first one stops the worker at once"
fi
phase snapshot || refuse "snapshot the run's shift policy could not be recorded" "run ns doctor, then run this again"
phase worktree || refuse "worktree the run has no worktree" "fix what the worktree step named, then run this again"

# unstage — the plan leaves staging, once the run holds everything it needs. A plan the team shares
# stays where teammates read and edit it. UNSTAGED is 1 once the plan has left.
UNSTAGED=0
unstage() {
  [ "$STAGED" -eq 1 ] || return 0
  if ns_site_shares "$WORKSPACE" plans; then
    ok "plan $PLAN stays in $(ns_layout_name "$NS" plans) as the team's record; the run works from its own copy"
    return 0
  fi
  if ! cmp -s "$PLAN_SNAP" "$PLAN_FILE"; then
    warn "plan $PLAN changed while Start ran: the run works from the revision it read, and the newer one stays in $(ns_layout_name "$NS" plans)"
    return 0
  fi
  rm -f "$PLAN_FILE" || refuse "plan could not take $PLAN_FILE out of staging" "remove it by hand; the run already holds it"
  UNSTAGED=1
  ok "plan $PLAN left staging"
}

# started — the plan's record names who started this run, and from which revision. A plan that left
# staging takes its record into the run; one still staged keeps it beside it.
record_start() {
  local who target record
  [ "$STAGED" -eq 1 ] && ns_plan_record_file "$NS" "$KEY" >/dev/null || return 0
  target="$(ns_work_target "$WORKSPACE" 2>/dev/null)" || target="$WORKSPACE"
  who="$(git -C "$target" config user.name 2>/dev/null | tr -d '\r\n')" || who=""
  record="$(ns_plan_record_file "$NS" "$KEY")"
  if [ "$UNSTAGED" -eq 1 ] && ! record="$(ns_plan_record_take "$NS" "$KEY")"; then
    warn "record the plan's record could not move from $(ns_layout_name "$NS" plan-records)/$KEY.md to $(ns_layout_name "$NS" run-plan-record)"
    record="$(ns_plan_record_file "$NS" "$KEY")"
  fi
  if ns_plan_record_append "$record" "$PLAN_SNAP" started "${who:-unknown}" "run $RUN"; then
    ok "record started by ${who:-unknown}"
  else
    warn "record the start could not be written to .nightshift/${record#"$NS"/}"
  fi
}

if [ "$BACKGROUND" -eq 0 ]; then
  unstage
  record_start
  ok "next run Start in this conversation with NIGHTSHIFT_RUN=$RUN"
  exit 0
fi

# ---------------------------------------------------------------- the background worker
# The command the coordinator runs again, with room after -- for the option the CLI asked for.
retry_run() {
  local cmd arg
  cmd="ns start-run --plan $(printf '%q' "$PLAN") --host $(printf '%q' "$HOST_NAME")"
  [ "$BACKGROUND" -eq 1 ] && cmd="$cmd --background"
  [ -n "$SETTINGS" ] && cmd="$cmd --settings $(printf '%q' "$SETTINGS")"
  [ -n "$BRANCH_ARG" ] && cmd="$cmd --branch $(printf '%q' "$BRANCH_ARG")"
  [ -z "$MODEL" ] || cmd="$cmd --model $(printf '%q' "$MODEL")"
  [ -z "$EFFORT" ] || cmd="$cmd --effort $(printf '%q' "$EFFORT")"
  cmd="$cmd --"
  if [ "${#EXTRA[@]}" -gt 0 ]; then
    for arg in "${EXTRA[@]}"; do
      cmd="$cmd $(printf '%q' "$arg")"
    done
  fi
  printf '%s' "$cmd"
}
PROJECT_ENV="$(ns_host_project_env "$HOST_NAME")"
PROMPT="$(ns_expand_injected_paths "$WORKSPACE" "$(rule "$WORKSPACE" freshRevivalPrompt "${NIGHTSHIFT_FRESH_PROMPT:-}")")"
[ -n "$PROMPT" ] || refuse "rules freshRevivalPrompt is missing from $(ns_layout_name "$NS" rules)" "run Setup again, then run this again"
SCOPE="$(ns_recovery_effective_scope "$WORKSPACE" "$HOST_NAME")"
PROGRAM="$(ns_background_worker_program "$WORKSPACE" "$HOST_NAME" "$SCOPE")" ||
  refuse "worker $NS_WORKER_ERR" "$(ns_recovery_repair "$WORKSPACE" "$SCOPE" 2>/dev/null || printf 'start the run in a conversation instead')"
command -v "$PROGRAM" >/dev/null 2>&1 ||
  refuse "worker $PROGRAM is not installed or not on PATH" "install and sign in to the $HOST_NAME CLI, then run this again"
WORK="$(ns_work_target "$WORKSPACE")" || refuse "worktree the run's work target cannot be resolved" "run ns doctor, then run this again"
ARMED="$(ns_layout_path "$NS" armed)"
: >"$ARMED" || refuse "armed could not write $ARMED" "check that .nightshift/ is writable, then run this again"
OUT="$(ns_layout_path "$NS" worker-output)"
set -- "$NS" "$HOST_NAME" "$WORK" "$PROJECT_ENV" "$WORKSPACE" "$OUT" "$SCOPE" "$PROMPT"
[ -z "$MODEL" ] || set -- "$@" --model "$MODEL"
[ -z "$EFFORT" ] || set -- "$@" --effort "$EFFORT"
if [ ${#EXTRA[@]} -gt 0 ]; then
  set -- "$@" -- "${EXTRA[@]}"
elif [ -n "$MODEL" ] || [ -n "$EFFORT" ]; then
  set -- "$@" --
fi
if ! PID="$(ns_start_background_worker "$@")"; then
  rm -f "$ARMED"
  case "$PID" in
    '' | *[!0-9]*) msg="${PID:-the $HOST_NAME CLI could not be started headless}" ;;
    *) msg="the $HOST_NAME CLI could not be started headless" ;;
  esac
  refuse "worker $msg" "check that $PROGRAM is installed and signed in, then run this again"
fi
# A worker that exits at once (a CLI stopped by a prompt it cannot answer headless, a missing sign-in)
# never worked the run: say so with the CLI's whole message and the command to retry with.
SETTLE="${NIGHTSHIFT_WORKER_SETTLE_SECONDS:-$(ns_worker_settle_seconds)}"
WAITED=0
while [ "$WAITED" -lt "$SETTLE" ] && kill -0 "$PID" 2>/dev/null; do
  sleep 1
  WAITED=$((WAITED + 1))
done
if ! kill -0 "$PID" 2>/dev/null; then
  rm -f "$ARMED"
  MSG="$(ns_worker_cli_text "$OUT")"
  refuse "worker the $HOST_NAME CLI exited at once: $MSG" \
    "read the message and the CLI's --help, add the option after --, and retry: $(retry_run)"
fi
printf '%s · shift started in the background (run %s, pid %s)\n' "$(ns_local_now second)" "$RUN" "$PID" >>"$(ns_layout_path "$NS" shift-log)"
ok "worker started for $RUN (pid $PID)"
unstage
record_start
if WM="$(bash "$_here/start-watchman.sh" --project "$WORKSPACE" --host "$HOST_NAME" 2>&1)"; then
  ok "$(printf '%s' "$WM" | tail -n 1)"
else
  warn "watchman did not arm for $RUN, so nothing revives its worker if it dies: $(printf '%s' "$WM" | tail -n 1)"
  printf 'repair run NIGHTSHIFT_RUN=%s ns start-watchman --host %s\n' "$RUN" "$HOST_NAME"
fi
exit 0
