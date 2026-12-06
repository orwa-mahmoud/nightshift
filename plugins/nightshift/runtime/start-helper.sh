#!/usr/bin/env bash
# start-helper.sh — hand one item of a running shift to a helper worker.
#
#   start-helper.sh --project DIR --item ID --host claude|codex|cursor [--run PARENT] [--review]
#                    [--model NAME] [--effort LEVEL] [-- CLI-arg...]
#   start-helper.sh --project DIR --item ID --worker NAME [--run PARENT] [--review]
#
# The run NIGHTSHIFT_RUN (or --run) names is the parent: the shift whose coordinator hands the item
# out. The helper is a run of its own, named <parent>-helper-<id>, living in
# runs/<parent>/helpers/helper-<id>/. Its record names its parent and its item. It keeps no copy of
# the parent's contract, deadline or policy, and its receipt, snags, parked decisions and shift-log
# lines go into the parent's records: those keys resolve in the parent's folder (state-layout.tsv
# marks them). Its own folder keeps its record and its worker's output log. It works in a worktree
# of its own, on a branch made from the commit the parent's worktree stands on now, and a headless
# worker of the host works it. A helper folder already at runs/<parent>-helper-<id>/ is left there
# and still found.
#
# With --review the run is the item's reviewer instead, runs/<parent>/helpers/review-<id>/, named
# <parent>-review-<id>, with role=review in its record: it reads the item, its diff, its receipt and
# its evidence in a worktree of its own, changes nothing, and appends what it finds to the parent's
# snag log.
#
# The record is written before the host starts, so a stop-work order written while the helper is
# being launched still finds it: Stop on the parent stops every helper its record names, and this
# launcher stops the helper itself when an order has appeared by the time the worker is running.
# A parent with a stop-work order starts no helper.
#
# --worker NAME runs the agent CLI that workers.custom.NAME names in rules.json. The command is
# that template, with {prompt} and {workdir} filled in. It is a helper or a reviewer, never the
# coordinator: no Nightshift hooks, lease, gate or revival. --model, --effort and arguments after
# -- are not added. A command written on an item line is never read. A custom worker that finishes
# at once keeps its worktree; its worker-result records the exit.
#
# --model and --effort are the common spelling. Each host puts them on its own command line.
# Anything after -- is passed to the host CLI as written, just before its prompt, and wins over
# that spelling. A flag the command omits comes from workers.helper, or from workers.reviewer
# when --review is set. An empty value there leaves that flag off. An explicit flag wins over
# the role, and anything after -- wins over both.
# A first launch whose worker exits at once is cleared: its worktree goes, and its branch too
# when that branch has no commit of its own, and the refusal prints the CLI's own message and
# the command to retry with. Starting a helper that has ended resumes it: the same worktree and
# branch, commits and uncommitted files kept, and a fresh worker told to continue from what is
# there. A helper that is still running is refused. No refusal tells anyone to delete a worktree
# or a run folder. A resume whose worker exits at once leaves that worktree and branch as they are.
#
# Prints one verdict per line: `ok helper <name>`, then `ok`, `warn` or `refuse` lines, each refusal
# followed by its `repair`.
# Exit: 0 started · 1 refused · 2 usage
set -u

_here="${BASH_SOURCE[0]%/*}"; [ "$_here" != "${BASH_SOURCE[0]}" ] || _here=.
_here="$(cd -P "$_here" && pwd)" || exit 2
# shellcheck source=plugins/nightshift/lib/lib.sh
. "$_here/../lib/lib.sh"

PROJECT="${CLAUDE_PROJECT_DIR:-${CODEX_PROJECT_DIR:-${CURSOR_PROJECT_DIR:-$PWD}}}"
ITEM=""
HOST_NAME=""
PARENT_ARG=""
ROLE=helper
MODEL=""
EFFORT=""
WORKER=""
EXTRA=()
while [ $# -gt 0 ]; do
  case "$1" in
    --project | --item | --host | --run | --model | --effort | --worker)
      [ $# -ge 2 ] || { printf 'start-helper: %s needs a value\n' "$1" >&2; exit 2; }
      case "$1" in
        --project) PROJECT="$2" ;;
        --item) ITEM="$2" ;;
        --host) HOST_NAME="$2" ;;
        --run) PARENT_ARG="$2" ;;
        --model) MODEL="$2" ;;
        --effort) EFFORT="$2" ;;
        --worker) WORKER="$2" ;;
      esac
      shift 2
      ;;
    --review) ROLE=review; shift ;;
    --)
      shift
      if [ $# -gt 0 ]; then EXTRA=("$@"); fi
      break
      ;;
    -h | --help)
      awk 'NR == 1 { next } !/^#/ { exit } { sub(/^# ?/, ""); print }' "$0"
      exit 2
      ;;
    *) printf 'start-helper: unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done
case "$ITEM" in
  '' | *[!a-z0-9]*) printf 'start-helper: --item needs the item id, the letters and digits of its <!-- id: --> comment\n' >&2; exit 2 ;;
esac
if [ -n "$WORKER" ]; then
  [ -z "$HOST_NAME" ] || { printf 'start-helper: --worker and --host cannot both be set\n' >&2; exit 2; }
  ns_custom_worker_name_ok "$WORKER" || { printf 'start-helper: --worker needs the name from workers.custom\n' >&2; exit 2; }
  if [ -n "$MODEL" ] || [ -n "$EFFORT" ] || [ "${#EXTRA[@]}" -gt 0 ]; then
    printf 'start-helper: a custom worker runs the command in rules.json; --model, --effort and extra arguments are not added\n' >&2
    exit 2
  fi
else
  ns_host_known "$HOST_NAME" || { printf 'start-helper: --host must name a host in hosts/: %s\n' "$(ns_host_names | tr '\n' ' ')" >&2; exit 2; }
fi

ok() { printf 'ok %s\n' "$1"; }
refuse() {
  printf 'refuse %s\n' "$1"
  [ -z "${2:-}" ] || printf 'repair %s\n' "$2"
  exit 1
}

WORKSPACE="$(ns_workspace_root "$PROJECT" 2>/dev/null)" || refuse "workspace no workspace at $PROJECT" "run Setup in the project first"
NS="$WORKSPACE/.nightshift"
[ -d "$NS" ] && [ ! -L "$NS" ] || refuse "workspace no .nightshift/ at $WORKSPACE" "run Setup in the project first"
ns_layout_per_run "$NS" punch-list ||
  refuse "layout this workspace keeps one shift at a time" "preview the move to run folders with ns migrate-state, make it with --apply, then run this again"
ns_run_choose "$NS" "$PARENT_ARG" || refuse "run $NS_RUN_ERR" "name the shift that hands the item out with --run or NIGHTSHIFT_RUN"
PARENT="$NIGHTSHIFT_RUN"
! ns_layout_helper_field "$NS" "$PARENT" parent >/dev/null ||
  refuse "run $PARENT is itself a helper" "hand items out from the shift that started it"
ns_layout_live "$NS" || refuse "run $PARENT is not on shift" "start the shift first; a helper works an item of a running shift"
[ ! -e "$(ns_layout_path "$NS" stop)" ] ||
  refuse "stop a stop-work order is in place for $PARENT, so no helper starts" "start the shift again first"
ITEM_LABEL="$(ns_item_rows "$(ns_layout_path "$NS" punch-list)" open | awk -F '\t' -v id="$ITEM" '$2 == id { print $1; exit }')"
[ -n "$ITEM_LABEL" ] ||
  refuse "item no open item with id $ITEM in $(ns_layout_name "$NS" punch-list)" "pass the id of an open item, from its <!-- id: --> comment"
# A model or effort the command did not name comes from this role. Resolved while the parent run
# is still current, so a member file selected for that shift still applies. --host stays required.
# A custom worker's command is the template in rules.json; the role's model and effort are not added.
if [ -n "$WORKER" ]; then
  ns_custom_worker_load "$WORKSPACE" "$WORKER" ||
    refuse "worker $NS_CUSTOM_ERR" "define it under workers.custom in rules.json, or work the item in the shift itself"
else
  role_default() { # <role.field> — the recorded value, or nothing when it records none
    local v
    v="$(ns_policy_pref "$WORKSPACE" workers "$1" || true)"
    case "$v" in
      '' | null) return 0 ;;
    esac
    printf '%s' "$v"
  }
  role_key=helper
  [ "$ROLE" = review ] && role_key=reviewer
  [ -n "$MODEL" ] || MODEL="$(role_default "$role_key.model")"
  [ -n "$EFFORT" ] || EFFORT="$(role_default "$role_key.effort")"
  if [ -n "$MODEL" ] || [ -n "$EFFORT" ]; then
    if [ ${#EXTRA[@]} -gt 0 ]; then
      ns_worker_launch_choice "$HOST_NAME" "$MODEL" "$EFFORT" "${EXTRA[@]}" ||
        refuse "worker $NS_WORKER_ERR" "change the model or the effort, then run this again"
    else
      ns_worker_launch_choice "$HOST_NAME" "$MODEL" "$EFFORT" ||
        refuse "worker $NS_WORKER_ERR" "change the model or the effort, then run this again"
    fi
  fi
fi

# ---------------------------------------------------------------- the helper's run
HELPER="$PARENT-$ROLE-$ITEM"
ns_run_name_ok "$HELPER" || refuse "helper $HELPER is not a run folder name"
PARENT_REL="$(ns_layout_run_dir "$NS" "$PARENT")" ||
  refuse "run $PARENT has no folder" "start the shift first; a helper works an item of a running shift"
DIR="$NS/$PARENT_REL/helpers/$ROLE-$ITEM"
LEGACY="$NS/runs/$HELPER"
# undo — take back the run folder. Once the helper has a worktree, take that back too, and its
# branch when that branch has no commit of its own, so a retry is not blocked by an empty branch.
# UNDO_KEPT_BRANCH names a branch that was left because it has a commit, or because it is the
# checkout's current branch. RESUME is 1 when this launch continues an ended helper in place:
# nothing that fails then takes the worktree, the branch or the run folder away.
UNDO_KEPT_BRANCH=""
RESUME=0
undo() {
  local record="" wt="" branch="" base="" checkout="" tip="" current="" armed=""
  UNDO_KEPT_BRANCH=""
  if [ "$RESUME" -eq 1 ]; then
    armed="$(ns_layout_path "$NS" armed 2>/dev/null || true)"
    [ -n "$armed" ] && rm -f "$armed"
    return 0
  fi
  record="$(ns_layout_path "$NS" shift-worktree 2>/dev/null || true)"
  if [ -n "$record" ] && [ -f "$record" ] && [ ! -L "$record" ]; then
    wt="$(ns_shift_worktree_field "$WORKSPACE" path 2>/dev/null || true)"
    branch="$(ns_shift_worktree_field "$WORKSPACE" branch 2>/dev/null || true)"
    base="$(ns_shift_worktree_field "$WORKSPACE" base 2>/dev/null || true)"
    checkout="$(ns_shift_worktree_field "$WORKSPACE" checkout 2>/dev/null || true)"
  fi
  if [ -n "$wt" ] && [ "$wt" != "$WORKSPACE" ] && [ "$wt" != "$checkout" ] && [ -e "$wt" ]; then
    if [ -n "$checkout" ] && [ -d "$checkout" ]; then
      git -C "$checkout" worktree remove --force "$wt" >/dev/null 2>&1 || true
      if [ -e "$wt" ]; then rm -rf "$wt"; fi
      git -C "$checkout" worktree prune >/dev/null 2>&1 || true
    else
      rm -rf "$wt"
    fi
  fi
  if [ -n "$checkout" ] && [ -d "$checkout" ] && [ -n "$branch" ] && [ -n "$base" ]; then
    tip="$(git -C "$checkout" rev-parse --verify --quiet "refs/heads/$branch" 2>/dev/null || true)"
    current="$(git -C "$checkout" symbolic-ref --quiet --short HEAD 2>/dev/null || true)"
    if [ -n "$tip" ] && [ "$tip" = "$base" ] && [ "$branch" != "$current" ]; then
      git -C "$checkout" branch -D "$branch" >/dev/null 2>&1 || true
    elif [ -n "$tip" ]; then
      UNDO_KEPT_BRANCH="$branch"
    fi
  fi
  rm -rf "$DIR"
  rmdir "${DIR%/*}" 2>/dev/null || true
}
# spent_helper — status 0 when the helper already at $DIR has ended and left no work: its worktree is
# gone or holds no change, and its branch is gone or has no commit of its own.
spent_helper() {
  local wt branch base checkout tip
  [ -d "$DIR" ] && [ ! -L "$DIR" ] || return 1
  ! NIGHTSHIFT_RUN="$HELPER" ns_layout_live "$NS" || return 1
  wt="$(NIGHTSHIFT_RUN="$HELPER" ns_shift_worktree_field "$WORKSPACE" path 2>/dev/null || true)"
  branch="$(NIGHTSHIFT_RUN="$HELPER" ns_shift_worktree_field "$WORKSPACE" branch 2>/dev/null || true)"
  base="$(NIGHTSHIFT_RUN="$HELPER" ns_shift_worktree_field "$WORKSPACE" base 2>/dev/null || true)"
  checkout="$(NIGHTSHIFT_RUN="$HELPER" ns_shift_worktree_field "$WORKSPACE" checkout 2>/dev/null || true)"
  if [ -n "$wt" ] && [ -d "$wt" ] && [ -n "$(git -C "$wt" status --porcelain 2>/dev/null)" ]; then return 1; fi
  [ -n "$branch" ] && [ -n "$checkout" ] && [ -d "$checkout" ] || return 0
  tip="$(git -C "$checkout" rev-parse --verify --quiet "refs/heads/$branch" 2>/dev/null || true)"
  [ -z "$tip" ] || [ "$tip" = "$base" ]
}
# A helper that ended with no work is cleared, so its item can be handed out again.
# One that ended and left commits or uncommitted files is resumed in place: the same folder,
# worktree and branch, with the previous ending and stop-work order lifted so this launch is
# the one a later start sees as running.
RUNNING="check its status; a helper that is still running is left as it is"
if spent_helper; then
  NIGHTSHIFT_RUN="$HELPER" undo
  ok "helper $HELPER already done - it had ended with no work; cleared it to start again"
fi
if [ -e "$DIR" ] || [ -L "$DIR" ] || [ -e "$LEGACY" ] || [ -L "$LEGACY" ]; then
  if NIGHTSHIFT_RUN="$HELPER" ns_layout_live "$NS"; then
    refuse "helper $HELPER already exists" "$RUNNING"
  fi
  home_rel="$(ns_layout_run_dir "$NS" "$HELPER" 2>/dev/null)" || home_rel=""
  if [ -z "$home_rel" ]; then
    refuse "helper $HELPER already exists" "$RUNNING"
  fi
  RESUME=1
  lock="$NS/$home_rel/run/.resume-lock"
  if ! ns_pid_lock "$lock"; then
    RESUME=0
    refuse "helper $HELPER could not claim its run folder" "check its status and try again"
  fi
  if NIGHTSHIFT_RUN="$HELPER" ns_layout_live "$NS"; then
    ns_pid_unlock "$lock"
    RESUME=0
    refuse "helper $HELPER already exists" "$RUNNING"
  fi
  saved_run="${NIGHTSHIFT_RUN-}"
  export NIGHTSHIFT_RUN="$HELPER"
  rm -f "$(ns_layout_path "$NS" ended)" "$(ns_layout_path "$NS" stop)"
  armed="$(ns_layout_path "$NS" armed)"
  if ! : >"$armed"; then
    ns_pid_unlock "$lock"
    if [ -n "$saved_run" ]; then export NIGHTSHIFT_RUN="$saved_run"; else unset NIGHTSHIFT_RUN; fi
    RESUME=0
    refuse "armed could not write $armed" "check that .nightshift/ is writable, then run this again"
  fi
  ns_pid_unlock "$lock"
  if [ -n "$saved_run" ]; then export NIGHTSHIFT_RUN="$saved_run"; else unset NIGHTSHIFT_RUN; fi
fi
if [ "$RESUME" -eq 0 ]; then
  mkdir -p "${DIR%/*}" ||
    refuse "helper could not make ${DIR%/*}" "check that .nightshift/ is writable, then run this again"
  if ! MKDIR_ERR="$(mkdir "$DIR" 2>&1)"; then
    if [ -e "$DIR" ] || [ -L "$DIR" ]; then
      refuse "helper $HELPER already exists" "$RUNNING"
    fi
    refuse "helper could not make $DIR: $MKDIR_ERR" "check that .nightshift/ is writable, then run this again"
  fi
fi
export NIGHTSHIFT_RUN="$HELPER"
RECORD="$(ns_layout_path "$NS" helper)"
# The command the coordinator runs again, with room after -- for the option the CLI asked for.
retry_command() {
  local cmd arg
  if [ -n "$WORKER" ]; then
    cmd="ns start-helper --item $(printf '%q' "$ITEM") --worker $(printf '%q' "$WORKER")"
  else
    cmd="ns start-helper --item $(printf '%q' "$ITEM") --host $(printf '%q' "$HOST_NAME")"
  fi
  [ "$ROLE" = helper ] || cmd="$cmd --review"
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
if ! mkdir -p "${RECORD%/*}" || ! { printf 'parent=%s\nitem=%s\n' "$PARENT" "$ITEM"; [ "$ROLE" = helper ] || printf 'role=%s\n' "$ROLE"; [ -z "$WORKER" ] || printf 'worker=%s\n' "$WORKER"; } >"$RECORD.$$" || ! mv -f "$RECORD.$$" "$RECORD"; then
  rm -f "$RECORD.$$"
  undo
  refuse "helper could not write its record $(ns_layout_name "$NS" helper)" "check that .nightshift/ is writable, then run this again"
fi

# Resolve the host with the helper's inherited policy before preparing a worktree.
# A custom worker was resolved from rules.json above; it has no host program and no scope.
if [ -z "$WORKER" ]; then
  SCOPE="$(ns_recovery_effective_scope "$WORKSPACE" "$HOST_NAME")"
  if ! PROGRAM="$(ns_background_worker_program "$WORKSPACE" "$HOST_NAME" "$SCOPE" || { printf '%s' "$NS_WORKER_ERR"; exit 1; })"; then
    undo
    refuse "worker $PROGRAM" "work the item in the shift itself"
  fi
  if ! command -v "$PROGRAM" >/dev/null 2>&1; then
    undo
    refuse "worker $PROGRAM is not installed or not on PATH" "install and sign in to the $HOST_NAME CLI, or work the item in the shift itself"
  fi
fi
ok "helper $HELPER"

# The helper's worktree, made the way the Start worktree phase makes a run's, from the parent's
# current commit.
WT_OUT="$(bash "$_here/start-preflight.sh" --project "$WORKSPACE" --phase worktree 2>&1)"
WT_RC=$?
printf '%s\n' "$WT_OUT" | grep -E '^(warn|refuse|explain|repair|ok worktree) ' || :
if [ "$WT_RC" -ne 0 ]; then
  undo
  refuse "worktree the helper has no worktree" "fix what the worktree step named, then run this again"
fi
WORK="$(ns_work_target "$WORKSPACE")" || {
  undo
  refuse "worktree the helper's work target cannot be resolved" "run ns doctor, then run this again"
}
if [ "$WORK" = "$(NIGHTSHIFT_RUN="$PARENT" ns_work_target "$WORKSPACE" 2>/dev/null)" ]; then
  undo
  refuse "worktree $PARENT works without a worktree of its own, so a helper would write the same files" \
    "set shift.isolation to worktree in the run's rules file and start the shift again, or work the item in the shift itself"
fi

# ---------------------------------------------------------------- the helper's worker
PROMPT="Nightshift helper: you are run $HELPER, a helper of the shift $PARENT. Work only item $ITEM of its punch list, in this worktree, as the Helpers section of the nightshift skill says: read it with ns punch-list item $ITEM, commit on this branch, write the item's receipt, never tick it, then stop."
if [ "$RESUME" -eq 1 ]; then
  PROMPT="Nightshift helper: you are run $HELPER, a helper of the shift $PARENT, resuming item $ITEM. Continue from the work already in this worktree, commits and uncommitted files included; do not start over. As the Helpers section of the nightshift skill says: read the item with ns punch-list item $ITEM, commit on this branch, write the item's receipt, never tick it, then stop."
fi
if [ "$ROLE" != helper ]; then
  PROMPT="Nightshift reviewer: you are run $HELPER, the reviewer of item $ITEM of the shift $PARENT, as the Helpers section of the nightshift skill says. Read the item with ns punch-list item $ITEM, the changes that made it in this worktree, its receipt and any evidence. Change no file and make no commit. Append each finding, or that you found none, to the shift's snag log, then stop."
  if [ "$RESUME" -eq 1 ]; then
    PROMPT="Nightshift reviewer: you are run $HELPER, the reviewer of item $ITEM of the shift $PARENT, resuming that review, as the Helpers section of the nightshift skill says. Continue from what is already in this worktree. Read the item with ns punch-list item $ITEM, the changes that made it in this worktree, its receipt and any evidence. Change no file and make no commit. Append each finding, or that you found none, to the shift's snag log, then stop."
  fi
fi
ARMED="$(ns_layout_path "$NS" armed)"
: >"$ARMED" || refuse "armed could not write $ARMED" "check that .nightshift/ is writable, then run this again"
# The helper's run is billed to its one item from here. No hook of the helper's own marks it: the
# headless worker holds no session, so its time and tokens close on this item when it clocks out.
if ns_receipts_enabled "$WORKSPACE" &&
  ! { ns_usage_mark_arm "$NS" && ns_usage_set_active "$NS" "$ITEM_LABEL"; }; then
  NIGHTSHIFT_RUN="$PARENT" ns_shift_log "$NS" "helper $HELPER: its usage could not be armed, so item $ITEM's receipt will not show its time and tokens"
fi
OUT="$(ns_layout_path "$NS" worker-output)"
if [ -n "$WORKER" ]; then
  if ! PID="$(ns_custom_worker_launch "$NS" "$WORKER" "$WORK" "$PROMPT" "$PARENT" "$HELPER")"; then
    rm -f "$ARMED"
    refuse "worker the custom worker could not be started" "check that $NS_CUSTOM_BIN is on PATH; the helper's worktree $WORK is left as it is"
  fi
else
  PROJECT_ENV="$(ns_host_project_env "$HOST_NAME")"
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
    refuse "worker $msg" "check that $PROGRAM is installed and signed in; the helper's worktree $WORK is left as it is"
  fi
fi
# A stop-work order that arrived while the worker was being started reaches it now.
PARENT_STOP="$(NIGHTSHIFT_RUN="$PARENT" ns_layout_path "$NS" stop)"
if [ -e "$PARENT_STOP" ] || [ -e "$(ns_layout_path "$NS" stop)" ]; then
  ns_helper_stop "$NS" "$HELPER" "stopped with its shift" >/dev/null || :
  refuse "stop a stop-work order arrived while $HELPER was starting, so it was stopped" "start the shift again before handing items out"
fi
# A host CLI that exits at once never worked the item. A custom worker's whole job may finish
# in that same moment, so its worktree stays and its worker-result records the exit.
if [ -z "$WORKER" ]; then
  SETTLE="${NIGHTSHIFT_WORKER_SETTLE_SECONDS:-$(ns_worker_settle_seconds)}"
  WAITED=0
  while [ "$WAITED" -lt "$SETTLE" ] && kill -0 "$PID" 2>/dev/null; do
    sleep 1
    WAITED=$((WAITED + 1))
  done
  if ! kill -0 "$PID" 2>/dev/null; then
    MSG="$(ns_worker_cli_text "$OUT")"
    NIGHTSHIFT_RUN="$PARENT" ns_shift_log "$NS" "helper $HELPER exited at once: $MSG"
    if [ "$RESUME" -eq 1 ]; then
      undo
      refuse "worker the $HOST_NAME CLI exited at once: $MSG" \
        "the worktree and branch were left as they are; read the message and the CLI's --help, add the option after --, and retry: $(retry_command)"
    fi
    undo
    if [ -n "$UNDO_KEPT_BRANCH" ]; then
      refuse "worker the $HOST_NAME CLI exited at once: $MSG" \
        "its branch $UNDO_KEPT_BRANCH has a commit of its own and was kept"
    fi
    refuse "worker the $HOST_NAME CLI exited at once: $MSG" \
      "read the message and the CLI's --help, add the option after --, and retry: $(retry_command)"
  fi
fi
if [ "$RESUME" -eq 1 ]; then
  NIGHTSHIFT_RUN="$PARENT" ns_shift_log "$NS" "helper $HELPER resumed on item $ITEM (pid $PID, worktree $WORK)"
else
  NIGHTSHIFT_RUN="$PARENT" ns_shift_log "$NS" "helper $HELPER started on item $ITEM (pid $PID, worktree $WORK)"
fi
ok "worker started for $HELPER (pid $PID) in $WORK"
[ "$RESUME" -eq 0 ] || ok "resumed $HELPER in its worktree"
exit 0
